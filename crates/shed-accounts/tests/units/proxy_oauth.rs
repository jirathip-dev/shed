use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_accounts::oauth::{dummy_jwt, extract_proxy_key};
use shed_accounts::proxy::Proxy;
use shed_proto::{AccountAdd, OAuthRefreshFormat, Provider, ProxyMode, ProxyOAuth, ProxyRecord};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{UnixListener, UnixStream};

use crate::support::Temp;

fn read_http(stream: &mut std::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut head_end = None;
    let mut need = 0usize;
    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if head_end.is_none()
            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let head = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
            need = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0);
            head_end = Some(pos + 4);
        }
        if let Some(end) = head_end
            && buf.len() >= end + need
        {
            break;
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

pub(crate) fn mock_server(
    handler: impl Fn(&str) -> (String, String, String) + Send + 'static,
) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let req = read_http(&mut stream);
            kept.lock().expect("lock").push(req.clone());
            let (status, content_type, body) = handler(&req);
            let resp = format!(
                "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).ok();
        }
    });
    (port, seen)
}

pub(crate) async fn send_raw(socket: &Path, raw: &str) -> (String, String) {
    let mut stream = UnixStream::connect(socket).await.expect("connect");
    stream.write_all(raw.as_bytes()).await.expect("write");
    let mut out = String::new();
    stream.read_to_string(&mut out).await.expect("read");
    let status = out.lines().next().unwrap_or_default().to_owned();
    (status, out)
}

pub(crate) fn serve_provider(dir: &Path, provider: &Provider) -> (PathBuf, PathBuf) {
    let state = dir.join("state.json");
    let socket = dir.join("proxy.sock");
    let listener = UnixListener::bind(&socket).expect("bind");
    let p = provider.clone();
    let home = dir.join("home");
    let proxy = Proxy::beside_with_home(
        &state,
        &home,
        Box::new(move |a| (a == p.agent).then(|| p.clone())),
    );
    tokio::spawn(Arc::new(proxy).serve(listener));
    (state, socket)
}

pub(crate) fn add_account_file(
    store: &Store,
    provider: &Provider,
    name: &str,
    rel: &str,
    content: &serde_json::Value,
) {
    let add = AccountAdd {
        provider: provider.agent.clone(),
        name: name.into(),
        ..AccountAdd::default()
    };
    let folder = store.add(provider, &add).expect("add").folder.expect("dir");
    std::fs::write(folder.join(rel), content.to_string()).expect("write");
}

pub(crate) fn alpha_provider(port: u16) -> Provider {
    Provider {
        id: "alpha".into(),
        agent: "alpha".into(),
        config_dir_var: Some("ALPHA_DIR".into()),
        proxy: Some(ProxyRecord {
            upstream: format!("http://127.0.0.1:{port}"),
            paths: vec!["/v1/".into()],
            base_url_var: "ALPHA_URL".into(),
            key_var: "ALPHA_KEY".into(),
            auth: "authorization: Bearer {token}".into(),
            append: BTreeMap::from([("x-beta".into(), "oauth-test".into())]),
            oauth: Some(ProxyOAuth {
                file: ".creds.json".into(),
                access_token: "/oauth/accessToken".into(),
                refresh_token: "/oauth/refreshToken".into(),
                expires_at: Some("/oauth/expiresAt".into()),
                refresh_url: Some(format!("http://127.0.0.1:{port}/oauth/refresh")),
                client_id: Some("cid-1".into()),
                refresh_format: OAuthRefreshFormat::Json,
                ..ProxyOAuth::default()
            }),
            ..ProxyRecord::default()
        }),
        ..Provider::default()
    }
}

#[tokio::test]
async fn oauth_passthrough_refreshes_on_401_and_rotates_on_repoint() {
    let dir = Temp::new("proxy-oauth-pass");
    let (port, seen) = mock_server(|req| {
        if req.starts_with("POST /oauth/refresh ") {
            return (
                "200 OK".into(),
                "application/json".into(),
                r#"{"access_token":"real-fresh-1","expires_in":3600}"#.into(),
            );
        }
        let lower = req.to_lowercase();
        if lower.contains("authorization: bearer real-stale-1") {
            (
                "401 Unauthorized".into(),
                "application/json".into(),
                "{}".into(),
            )
        } else if lower.contains("authorization: bearer real-fresh-1") {
            (
                "200 OK".into(),
                "application/json".into(),
                r#"{"ok":"acct1"}"#.into(),
            )
        } else if lower.contains("authorization: bearer real-acct-2") {
            (
                "200 OK".into(),
                "application/json".into(),
                r#"{"ok":"acct2"}"#.into(),
            )
        } else {
            (
                "403 Forbidden".into(),
                "application/json".into(),
                "{}".into(),
            )
        }
    });
    let provider = alpha_provider(port);
    let (state, socket) = serve_provider(&dir.0, &provider);
    let store = Store::beside(&state);
    for (name, tok) in [("one", "real-stale-1"), ("two", "real-acct-2")] {
        let creds = serde_json::json!({
            "oauth": { "accessToken": tok, "refreshToken": "rt-secret", "expiresAt": 4_102_444_800_000_u64 }
        });
        add_account_file(&store, &provider, name, ".creds.json", &creds);
    }
    let keys = Keys::beside(&state);
    let (key, _) = keys
        .mint(("lane-1", "run-1"), ("alpha", "one"), true)
        .expect("mint");
    let req = format!(
        "POST /v1/messages HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {key}\r\nx-api-key: caller-junk\r\ncontent-length: 2\r\n\r\n{{}}"
    );
    let (status, body) = send_raw(&socket, &req).await;
    assert!(
        status.contains("200") && body.contains(r#"{"ok":"acct1"}"#),
        "{status} {body}"
    );
    let reqs = seen.lock().expect("seen").clone();
    assert_eq!(reqs.len(), 3, "{reqs:?}");
    let last = reqs[2].to_lowercase();
    assert!(
        last.contains("x-beta: oauth-test")
            && !last.contains("caller-junk")
            && !last.contains(&key)
    );
    keys.repoint("lane-1", "two");
    let (status, body) = send_raw(&socket, &req).await;
    assert!(
        status.contains("200") && body.contains(r#"{"ok":"acct2"}"#),
        "{status} {body}"
    );
}

#[tokio::test]
async fn synthetic_refresh_and_dummy_jwt_strip_account_header_and_inject_real_auth() {
    let dir = Temp::new("proxy-oauth-jwt");
    let (port, seen) = mock_server(|req| {
        let lower = req.to_lowercase();
        if lower.contains("authorization: bearer real-jwt-token")
            && lower.contains("x-acct-id: real-acct-99")
            && !lower.contains("acct-dummy")
        {
            (
                "200 OK".into(),
                "application/json".into(),
                r#"{"checked":true}"#.into(),
            )
        } else {
            (
                "401 Unauthorized".into(),
                "application/json".into(),
                "{}".into(),
            )
        }
    });
    let provider = Provider {
        id: "beta".into(),
        agent: "beta".into(),
        config_dir_var: Some("BETA_DIR".into()),
        proxy: Some(ProxyRecord {
            upstream: format!("http://127.0.0.1:{port}"),
            paths: vec!["/backend-api/".into(), "/oauth/token".into()],
            auth: "authorization: Bearer {token}".into(),
            strip: vec!["x-acct-id".into()],
            synthetic_refresh_path: Some("/oauth/token".into()),
            oauth: Some(ProxyOAuth {
                file: "auth.json".into(),
                access_token: "/tokens/access_token".into(),
                refresh_token: "/tokens/refresh_token".into(),
                account_id: Some("/tokens/account_id".into()),
                account_id_header: Some("x-acct-id".into()),
                ..ProxyOAuth::default()
            }),
            ..ProxyRecord::default()
        }),
        ..Provider::default()
    };
    let (state, socket) = serve_provider(&dir.0, &provider);
    let auth_json = serde_json::json!({
        "tokens": { "access_token": "real-jwt-token", "refresh_token": "real-rt", "account_id": "real-acct-99" }
    });
    add_account_file(
        &Store::beside(&state),
        &provider,
        "work",
        "auth.json",
        &auth_json,
    );
    let (key, _) = Keys::beside(&state)
        .mint(("lane-2", "run-2"), ("beta", "work"), false)
        .expect("mint");
    let body = format!(r#"{{"grant_type":"refresh_token","refresh_token":"{key}"}}"#);
    let refresh_req = format!(
        "POST /oauth/token HTTP/1.1\r\nhost: localhost\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
    let (status, resp) = send_raw(&socket, &refresh_req).await;
    assert!(status.contains("200"), "{status} {resp}");
    let parsed: serde_json::Value =
        serde_json::from_str(resp.split("\r\n\r\n").nth(1).unwrap_or_default()).expect("json");
    assert_eq!(
        extract_proxy_key(parsed["access_token"].as_str().expect("jwt")).as_deref(),
        Some(key.as_str())
    );
    assert!(seen.lock().expect("seen").is_empty());
    let jwt = dummy_jwt(&key);
    for sent in ["x-acct-id: acct-dummy\r\n", ""] {
        let api_req = format!(
            "GET /backend-api/check HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {jwt}\r\n{sent}\r\n"
        );
        let (status, resp) = send_raw(&socket, &api_req).await;
        assert!(
            status.contains("200") && resp.contains(r#"{"checked":true}"#),
            "{sent:?}: {status} {resp}"
        );
    }
    let bad_req = format!(
        "GET /admin/secret HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {jwt}\r\n\r\n"
    );
    let (status, _) = send_raw(&socket, &bad_req).await;
    assert!(status.contains("400"), "{status}");
}

fn gamma_provider(port: u16) -> Provider {
    Provider {
        id: "gamma".into(),
        agent: "gamma".into(),
        config_dir_var: Some("GAMMA_DIR".into()),
        proxy: Some(ProxyRecord {
            upstream: format!("http://127.0.0.1:{port}"),
            paths: vec!["/v1beta/".into(), "/v1/".into()],
            auth: "authorization: Bearer {token}".into(),
            mode: ProxyMode::CloudCode,
            oauth: Some(ProxyOAuth {
                file: "tok.json".into(),
                access_token: "/access_token".into(),
                refresh_token: "/refresh_token".into(),
                expires_at: Some("/expiry".into()),
                account_id: Some("/project_id".into()),
                token_uri_pointer: Some("/token_uri".into()),
                client_id_pointer: Some("/client_id".into()),
                client_secret_pointer: Some("/client_secret".into()),
                refresh_format: OAuthRefreshFormat::Form,
                ..ProxyOAuth::default()
            }),
            ..ProxyRecord::default()
        }),
        ..Provider::default()
    }
}

#[tokio::test]
async fn cloud_code_mode_translates_models_sse_and_form_refresh() {
    let dir = Temp::new("proxy-oauth-cc");
    let (port, seen) = mock_server(|req| {
        if req.starts_with("POST /token ") {
            return (
                "200 OK".into(),
                "application/json".into(),
                r#"{"access_token":"cc-fresh-tok","expires_in":3600}"#.into(),
            );
        }
        if !req
            .to_lowercase()
            .contains("authorization: bearer cc-fresh-tok")
        {
            return (
                "401 Unauthorized".into(),
                "application/json".into(),
                "{}".into(),
            );
        }
        if req.starts_with("POST /v1internal:fetchAvailableModels ") {
            return (
                "200 OK".into(),
                "application/json".into(),
                r#"{"models":{"m-fast":{"displayName":"Fast Model"}}}"#.into(),
            );
        }
        if req.starts_with("POST /v1internal:streamGenerateContent?alt=sse ") {
            return (
                "200 OK".into(),
                "text/event-stream".into(),
                "data: {\"response\":{\"candidates\":[{\"text\":\"hi\"}]}}\n\n".into(),
            );
        }
        (
            "404 Not Found".into(),
            "application/json".into(),
            "{}".into(),
        )
    });
    let provider = gamma_provider(port);
    let (state, socket) = serve_provider(&dir.0, &provider);
    let tok = serde_json::json!({
        "access_token": "cc-expired",
        "refresh_token": "cc-rt",
        "expiry": 1_000_u64,
        "project_id": "proj-123",
        "token_uri": format!("http://127.0.0.1:{port}/token"),
        "client_id": "cid",
        "client_secret": "csec",
    });
    add_account_file(&Store::beside(&state), &provider, "work", "tok.json", &tok);
    let (key, _) = Keys::beside(&state)
        .mint(("lane-3", "run-3"), ("gamma", "work"), false)
        .expect("mint");
    let models_req = format!(
        "GET /v1beta/models HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {key}\r\n\r\n"
    );
    let (status, resp) = send_raw(&socket, &models_req).await;
    assert!(
        status.contains("200") && resp.contains(r#""name":"models/m-fast""#),
        "{status} {resp}"
    );
    let gen_body = r#"{"contents":[{"text":"hello"}]}"#;
    let gen_req = format!(
        "POST /v1beta/models/m-fast:streamGenerateContent?alt=sse HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {key}\r\ncontent-length: {}\r\n\r\n{gen_body}",
        gen_body.len()
    );
    let (status, resp) = send_raw(&socket, &gen_req).await;
    assert!(
        status.contains("200") && resp.contains(r#"data: {"candidates":[{"text":"hi"}]}"#),
        "{status} {resp}"
    );
    let reqs = seen.lock().expect("seen").clone();
    assert!(
        reqs.iter()
            .any(|r| r.contains(r#""project":"proj-123""#) && r.contains(r#""model":"m-fast""#))
    );
}
