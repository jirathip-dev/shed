use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_accounts::proxy::{Proxy, Refusals};
use shed_core::clock;
use shed_proto::flow::{Flow, key::State};
use shed_proto::{AccountAdd, Provider, ProxyRecord};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{UnixListener, UnixStream};

use crate::support::{Temp, removed};

const TOKEN: &str = "sk-fake-oat01-0123456789abcdef";

type Seen = Arc<Mutex<Vec<String>>>;

fn upstream(status: &'static str) -> (u16, Seen) {
    upstream_held(status, Arc::default())
}

fn upstream_held(status: &'static str, gate: Arc<Mutex<()>>) -> (u16, Seen) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = listener.local_addr().expect("addr").port();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut conn in listener.incoming().map_while(Result::ok) {
            let mut reader = BufReader::new(conn.try_clone().expect("clone"));
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("a line");
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().expect("a length");
                }
                if line.trim().is_empty() {
                    break;
                }
                head += &line;
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).expect("the body");
            kept.lock()
                .expect("seen")
                .push(head + &String::from_utf8_lossy(&body));
            drop(gate.lock().expect("gate"));
            let reply = "event: message_stop\n";
            let answer = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nx-up: yes\r\nSet-Cookie: sid=up\r\n\r\n{reply}",
                reply.len()
            );
            conn.write_all(answer.as_bytes()).expect("answered");
        }
    });
    (port, seen)
}

fn record(port: u16) -> Provider {
    Provider {
        agent: "fake".into(),
        config_dir_var: Some("FAKE_HOME".into()),
        proxy: Some(ProxyRecord {
            upstream: format!("http://127.0.0.1:{port}"),
            paths: vec!["/v1/".into()],
            base_url_var: "FAKE_BASE_URL".into(),
            key_var: "FAKE_KEY".into(),
            auth: "authorization: Bearer {token}".into(),
            append: BTreeMap::from([("anthropic-beta".into(), "oauth-2025-04-20".into())]),
            ..ProxyRecord::default()
        }),
        ..Provider::default()
    }
}

fn served(dir: &Path, provider: &Provider) -> (PathBuf, PathBuf) {
    served_telling(dir, provider, Box::new(|_, _| {}))
}

fn served_telling(dir: &Path, provider: &Provider, refusals: Refusals) -> (PathBuf, PathBuf) {
    let state = dir.join("state.json");
    let file = dir.join("work.token");
    std::fs::write(&file, TOKEN).expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    let add = AccountAdd {
        provider: "fake".into(),
        name: "work".into(),
        token_file: Some(file),
        ..AccountAdd::default()
    };
    Store::beside(&state).add(provider, &add).expect("added");
    let socket = dir.join("proxy.sock");
    let listener = UnixListener::bind(&socket).expect("bound");
    let record = provider.clone();
    let records = Box::new(move |agent: &str| (agent == "fake").then(|| record.clone()));
    let proxy = Proxy::beside(&state, records).telling(refusals);
    tokio::spawn(Arc::new(proxy).serve(listener));
    (state, socket)
}

async fn call(socket: &Path, key: &str, path: &str) -> (String, String) {
    let body = r#"{"model":"opus","messages":[]}"#;
    let request = format!(
        "POST {path} HTTP/1.1\r\nhost: proxy\r\nx-api-key: {key}\r\nauthorization: Bearer junk-auth\r\n\
         anthropic-beta: claude-code-20250219\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
    raw(socket, &request).await
}

async fn raw(socket: &Path, request: &str) -> (String, String) {
    let mut stream = UnixStream::connect(socket).await.expect("connected");
    stream.write_all(request.as_bytes()).await.expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.expect("an answer");
    let (status, rest) = answer.split_once("\r\n").unwrap_or_default();
    (status.to_owned(), rest.to_owned())
}

#[tokio::test]
async fn a_chunked_body_goes_upstream_whole_and_its_scratch_file_is_removed() {
    let dir = Temp::new("proxy-chunked");
    let (port, seen) = upstream("200 OK");
    let (state, socket) = served(&dir.0, &record(port));
    let (key, _) = Keys::beside(&state)
        .mint(("box/a", "ra"), ("fake", "work"), false)
        .expect("minted");
    let request = format!(
        "POST /v1/messages HTTP/1.1\r\nx-api-key: {key}\r\ntransfer-encoding: chunked\r\n\r\n\
         7\r\n{{\"a\":1,\r\n9;ext=1\r\n\"b\":\"xy\"}}\r\n0\r\n\r\n"
    );
    let (status, body) = raw(&socket, &request).await;
    assert!(status.contains("200"), "{status} {body}");
    let up = seen.lock().expect("seen").clone();
    assert_eq!(up.len(), 1);
    assert!(up[0].ends_with(r#"{"a":1,"b":"xy"}"#), "{}", up[0]);
    let left = std::fs::read_dir(dir.0.join("proxy-bodies")).map_or(0, Iterator::count);
    assert_eq!(left, 0, "the request body file is removed after the call");
}

#[tokio::test]
async fn an_oversized_or_malformed_body_is_refused_before_upstream() {
    let dir = Temp::new("proxy-oversized");
    let (port, seen) = upstream("200 OK");
    let (state, socket) = served(&dir.0, &record(port));
    let (key, _) = Keys::beside(&state)
        .mint(("box/a", "ra"), ("fake", "work"), false)
        .expect("minted");
    let big = format!(
        "POST /v1/messages HTTP/1.1\r\nx-api-key: {key}\r\ncontent-length: {}\r\n\r\n",
        (64_usize << 20) + 1
    );
    let (status, body) = raw(&socket, &big).await;
    assert!(
        status.contains("413") && body.contains("64 MiB"),
        "{status} {body}"
    );
    let huge_chunk = format!(
        "POST /v1/messages HTTP/1.1\r\nx-api-key: {key}\r\ntransfer-encoding: chunked\r\n\r\n4000001\r\n"
    );
    let (status, body) = raw(&socket, &huge_chunk).await;
    assert!(status.contains("413"), "{status} {body}");
    let bad = format!(
        "POST /v1/messages HTTP/1.1\r\nx-api-key: {key}\r\ntransfer-encoding: chunked\r\n\r\nzz\r\n"
    );
    let (status, body) = raw(&socket, &bad).await;
    assert!(
        status.contains("400") && body.contains("chunked"),
        "{status} {body}"
    );
    assert!(seen.lock().expect("seen").is_empty());
}

#[tokio::test]
async fn bug_956_a_live_key_is_signed_with_the_token_and_a_bad_path_or_dead_key_never_reaches_upstream()
 {
    let dir = Temp::new("proxy-signed");
    let (port, seen) = upstream("200 OK");
    let (state, socket) = served(&dir.0, &record(port));
    let keys = Keys::beside(&state);
    let (live, _) = keys
        .mint(("box/a", "ra"), ("fake", "work"), false)
        .expect("minted");
    let (gone, gone_key) = keys
        .mint(("box/b", "rb"), ("fake", "work"), false)
        .expect("minted");
    let (ended, ended_key) = keys
        .mint(("box/c", "rc"), ("fake", "work"), false)
        .expect("minted");

    let (status, body) = call(&socket, &live, "/v1/messages").await;
    assert!(status.contains("200"), "{status} {body}");
    assert!(
        body.contains("x-up: yes") && body.contains("message_stop") && !body.contains("sid=up"),
        "{body}"
    );
    let up = seen.lock().expect("seen").clone();
    assert_eq!(up.len(), 1);
    let head = up[0].to_lowercase();
    assert!(
        head.contains(&format!("authorization: bearer {}", TOKEN.to_lowercase())),
        "{head}"
    );
    assert!(
        head.contains("anthropic-beta: claude-code-20250219,oauth-2025-04-20"),
        "{head}"
    );
    assert!(
        !head.contains("x-api-key") && !head.contains("junk-auth") && !head.contains(&live),
        "{head}"
    );
    assert!(
        up[0].ends_with(r#"{"model":"opus","messages":[]}"#),
        "{}",
        up[0]
    );

    for path in [
        "/v2/messages",
        "@127.0.0.1:9/v1/",
        "/v1/@x",
        "/v1/#@x",
        "v1/messages",
        "/v1\\@x",
        "/v1/../admin",
        "/v1/./../admin",
        "/v1/%2e%2E/admin",
        "/v1/.%2e?x=1",
    ] {
        let (status, body) = call(&socket, &live, path).await;
        assert!(
            status.contains("400") && body.contains("proxy.paths"),
            "{path}: {status} {body}"
        );
    }
    let ended_flow = |row: &str| Flow {
        state: State::Ended,
        since: 0,
        row: row.into(),
        stuck: None,
    };
    keys.flowed(&gone_key.id, &ended_flow("K4"), None);
    keys.flowed(&ended_key.id, &ended_flow("K6"), None);
    for key in [gone.as_str(), ended.as_str(), "shk-nope", ""] {
        let (status, body) = call(&socket, key, "/v1/messages").await;
        assert!(
            status.contains("401") && body.contains("unknown, revoked or ended key"),
            "{status} {body}"
        );
        assert!(body.contains("x-should-retry: false\r\n"), "{body}");
    }
    assert_eq!(
        seen.lock().expect("seen").len(),
        1,
        "refused calls never reach upstream"
    );
}

#[tokio::test]
async fn bug_956_only_a_refusal_that_no_retry_can_change_tells_the_client_not_to_try_again() {
    let dir = Temp::new("proxy-no-retry");
    let (port, seen) = upstream("401 Unauthorized");
    let (state, socket) = served(&dir.0, &record(port));
    let keys = Keys::beside(&state);
    let mint = |lane: &str, account: &str| {
        let minted = keys.mint((lane, lane), ("fake", account), false);
        minted.expect("minted")
    };
    let final_word = |body: &str| body.contains("x-should-retry: false\r\n");
    let mut dead = vec!["shk-nope".to_owned(), String::new()];
    for row in ["K4", "K6"] {
        let (secret, key) = mint(row, "work");
        for _ in 0..2 {
            let (status, body) = call(&socket, &secret, "/v1/messages").await;
            assert!(status.contains("401"), "{status} {body}");
            assert!(!final_word(&body), "a live key, its token rejected: {body}");
        }
        let ended = Flow {
            state: State::Ended,
            since: 0,
            row: row.into(),
            stuck: None,
        };
        keys.flowed(&key.id, &ended, None);
        dead.push(secret);
    }
    assert_eq!(
        seen.lock().expect("seen").len(),
        1,
        "the first 401 is the upstream's, the rest are the proxy's own"
    );
    for key in &dead {
        let (status, body) = call(&socket, key, "/v1/messages").await;
        assert!(
            status.contains("401") && final_word(&body),
            "{status} {body}"
        );
    }
    let (signed_out, _) = mint("box/out", "nobody");
    let (status, body) = call(&socket, &signed_out, "/v1/messages").await;
    assert!(status.contains("502"), "{status} {body}");
    assert!(!final_word(&body), "a login may come back: {body}");
}

#[tokio::test]
async fn the_path_is_checked_before_the_token_file_opens() {
    let dir = Temp::new("proxy-path-first");
    let (port, seen) = upstream("200 OK");
    let (state, socket) = served(&dir.0, &record(port));
    let (key, _) = Keys::beside(&state)
        .mint(("box/a", "ra"), ("fake", "work"), false)
        .expect("minted");
    let file = dir.0.join("accounts/fake/work.token");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    let (status, body) = call(&socket, &key, "/v2/messages").await;
    assert!(
        status.contains("400") && !body.contains("chmod"),
        "{status} {body}"
    );
    let (status, body) = call(&socket, &key, "/v1/messages").await;
    assert!(
        status.contains("502") && body.contains("chmod 600"),
        "the token file opened: {status} {body}"
    );
    assert!(seen.lock().expect("seen").is_empty());
}

#[tokio::test]
async fn a_late_401_for_a_removed_account_leaves_the_next_one_of_its_name_its_token() {
    for token in [TOKEN, "sk-fake-oat01-another"] {
        let dir = Temp::new("proxy-late");
        let gate = Arc::new(Mutex::new(()));
        let (port, seen) = upstream_held("401 Unauthorized", Arc::clone(&gate));
        let provider = record(port);
        let (state, socket) = served(&dir.0, &provider);
        let (key, _) = Keys::beside(&state)
            .mint(("box/a", "ra"), ("fake", "work"), false)
            .expect("minted");
        let (held, ready) = tokio::sync::oneshot::channel();
        let swap = {
            let (provider, store) = (provider.clone(), Store::beside(&state));
            let file = dir.0.join("work.token");
            tokio::task::spawn_blocking(move || {
                let _shut = gate.lock().expect("gate");
                held.send(()).expect("waited for");
                let asked = || !seen.lock().expect("seen").is_empty();
                assert!(clock::poll(clock::PATIENCE, asked), "it never asked");
                removed(&store, &provider);
                std::fs::write(&file, token).expect("write");
                let add = AccountAdd {
                    provider: "fake".into(),
                    name: "work".into(),
                    token_file: Some(file),
                    ..AccountAdd::default()
                };
                store.add(&provider, &add).expect("added again");
            })
        };
        ready.await.expect("held");
        let (status, _) = call(&socket, &key, "/v1/messages").await;
        assert!(status.contains("401"), "{status}");
        swap.await.expect("swapped");
        let now = Store::beside(&state).account(&provider, "work");
        let held = now.expect("account").token.expect("a token");
        assert!(!held.rejected, "{held:?}");
    }
}

#[tokio::test]
async fn an_upstream_401_marks_the_token_rejected_once_not_per_lane() {
    let dir = Temp::new("proxy-rejected");
    let (port, seen) = upstream("401 Unauthorized");
    let provider = record(port);
    let (state, socket) = served(&dir.0, &provider);
    let keys = Keys::beside(&state);
    let lanes = ["box/a", "box/b"].map(|t| {
        keys.mint((t, "r"), ("fake", "work"), false)
            .expect("minted")
            .0
    });
    for key in lanes.iter().chain(&lanes) {
        let (status, _) = call(&socket, key, "/v1/messages").await;
        assert!(status.contains("401"), "{status}");
    }
    assert_eq!(
        seen.lock().expect("seen").len(),
        1,
        "one call went upstream, then the proxy refused"
    );
    let store = Store::beside(&state);
    let token = store
        .account(&provider, "work")
        .expect("account")
        .token
        .expect("a token");
    assert!(token.rejected, "{token:?}");
    let (_, body) = call(&socket, &lanes[0], "/v1/messages").await;
    assert!(
        body.contains("shed account login fake work --token"),
        "{body}"
    );
    let file = std::fs::File::options()
        .write(true)
        .open(dir.0.join("accounts/fake/work.token"))
        .expect("the token file");
    let later =
        std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(token.saved_at + 60);
    file.set_modified(later).expect("a new token's date");
    call(&socket, &lanes[0], "/v1/messages").await;
    assert_eq!(
        seen.lock().expect("seen").len(),
        2,
        "a new token goes upstream again"
    );
}

fn busy_then_streaming(end: std::sync::mpsc::Receiver<()>) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for mut conn in listener.incoming().map_while(Result::ok) {
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") {
                conn.read_exact(&mut byte).expect("a head");
                head.push(byte[0]);
            }
            let head = String::from_utf8(head).expect("utf8").to_lowercase();
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "));
            let length = length.map_or(0, |n| n.parse().expect("a length"));
            conn.read_exact(&mut vec![0; length]).expect("the body");
            if head.contains("/v1/stream ") {
                conn.write_all(b"HTTP/1.1 200 OK\r\n\r\nfirst\n")
                    .expect("begun");
                end.recv().expect("told to end");
            } else {
                let status = if head.contains("/v1/ok ") {
                    "200 OK"
                } else {
                    "429 Too Many Requests"
                };
                write!(conn, "HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n").expect("answered");
            }
        }
    });
    port
}

#[tokio::test]
async fn only_model_calls_count_as_refused_and_a_streamed_answer_clears_it_at_its_start() {
    let dir = Temp::new("proxy-refused");
    let (end, held) = std::sync::mpsc::channel();
    let provider = record(busy_then_streaming(held));
    let told = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&told);
    let refusals: Refusals = Box::new(move |_, why| {
        let why = why.map(str::to_owned);
        kept.lock().expect("told").push(why);
    });
    let (state, socket) = served_telling(&dir.0, &provider, refusals);
    let (key, _) = Keys::beside(&state)
        .mint(("box/a", "ra"), ("fake", "work"), false)
        .expect("minted");
    let get = |path: &str| format!("GET {path} HTTP/1.1\r\nx-api-key: {key}\r\n\r\n");
    for _ in 0..4 {
        let (status, _) = raw(&socket, &get("/v1/usage")).await;
        assert!(status.contains("429"), "{status}");
    }
    call(&socket, &key, "/v1/messages").await;
    call(&socket, &key, "/v1/messages").await;
    raw(&socket, &get("/v1/usage")).await;
    raw(&socket, &get("/v1/ok")).await;
    assert_eq!(*told.lock().expect("told"), []);
    call(&socket, &key, "/v1/messages").await;
    let refused = Some("429 Too Many Requests".to_owned());
    assert_eq!(*told.lock().expect("told"), std::slice::from_ref(&refused));

    let mut stream = UnixStream::connect(&socket).await.expect("connected");
    let request = get("/v1/stream").replacen("GET", "POST", 1);
    stream.write_all(request.as_bytes()).await.expect("sent");
    let mut answer = Vec::new();
    while !answer.ends_with(b"first\n") {
        answer.push(stream.read_u8().await.expect("the first part"));
    }
    assert_eq!(*told.lock().expect("told"), [refused, None]);
    end.send(()).expect("ended");
    stream.read_to_end(&mut answer).await.expect("the end");
}
