use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_accounts::signers::Signers;
use shed_accounts::token::Token;
use shed_proto::{CredentialsRecord, Provider};

use crate::proxy_oauth::{add_account_file, alpha_provider, mock_server, send_raw, serve_provider};
use crate::support::Temp;

type Seen = Arc<Mutex<Vec<String>>>;

fn answer(status: &str, body: String) -> (String, String, String) {
    (status.to_owned(), "application/json".to_owned(), body)
}

type Meanwhile = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

fn rotating(meanwhile: Meanwhile) -> (u16, Seen) {
    let newest = Mutex::new(0u32);
    mock_server(move |req| {
        let mut newest = newest.lock().expect("lock");
        if req.starts_with("POST /oauth/refresh ") {
            if !req.contains(&format!(r#""refresh_token":"rt-{newest}""#)) {
                return answer("400 Bad Request", r#"{"error":"invalid_grant"}"#.into());
            }
            if let Some(change) = meanwhile.lock().expect("lock").take() {
                change();
            }
            *newest += 1;
            let tokens = json!({
                "access_token": format!("at-{newest}"),
                "refresh_token": format!("rt-{newest}"),
                "expires_in": 3600,
            });
            return answer("200 OK", tokens.to_string());
        }
        if *newest > 0 && req.contains(&format!("Bearer at-{newest}\r\n")) {
            answer("200 OK", r#"{"ok":true}"#.into())
        } else {
            answer("401 Unauthorized", "{}".into())
        }
    })
}

fn login(token: u32, expires_at: &Value) -> Value {
    json!({"oauth": {
        "accessToken": format!("at-{token}"),
        "refreshToken": format!("rt-{token}"),
        "expiresAt": expires_at,
    }})
}

struct Lab {
    dir: Temp,
    socket: PathBuf,
    store: Store,
    provider: Provider,
    request: String,
    seen: Seen,
    meanwhile: Meanwhile,
    key: String,
}

impl Lab {
    fn new(name: &str, creds: &Value, edit: impl FnOnce(&mut Provider, &Path)) -> Self {
        let dir = Temp::new(name);
        let meanwhile = Meanwhile::default();
        let (port, seen) = rotating(Arc::clone(&meanwhile));
        let mut provider = alpha_provider(port);
        edit(&mut provider, &dir.0);
        let (state, socket) = serve_provider(&dir.0, &provider);
        let store = Store::beside(&state);
        add_account_file(&store, &provider, "one", ".creds.json", creds);
        let minted = Keys::beside(&state).mint(("lane", "run"), ("alpha", "one"), false);
        let (key, kept) = minted.expect("minted");
        let request = format!(
            "GET /v1/models HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {key}\r\n\r\n"
        );
        Self {
            dir,
            socket,
            store,
            provider,
            request,
            seen,
            meanwhile,
            key: kept.id,
        }
    }

    async fn call(&self) -> (String, String) {
        send_raw(&self.socket, &self.request).await
    }

    fn file(&self) -> PathBuf {
        let folder = self.store.folder(&self.provider, "one").expect("folder");
        folder.expect("a folder").join(".creds.json")
    }

    fn saved(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.file()).expect("read")).expect("json")
    }

    fn refreshes(&self) -> usize {
        let seen = self.seen.lock().expect("seen");
        seen.iter().filter(|r| r.contains("/oauth/refresh")).count()
    }
}

#[tokio::test]
async fn calls_at_the_same_time_refresh_a_login_once() {
    let old = login(0, &json!(1_000));
    let lab = Lab::new("refresh-once", &old, |_, _| {});
    let calls = tokio::join!(lab.call(), lab.call(), lab.call(), lab.call());
    for (status, body) in [calls.0, calls.1, calls.2, calls.3] {
        assert!(status.contains("200"), "{status} {body}");
    }
    assert_eq!(lab.refreshes(), 1);
    assert_eq!(lab.saved()["oauth"]["refreshToken"], "rt-1");
}

#[tokio::test]
async fn calls_refused_at_the_same_time_refresh_a_login_once() {
    let old = login(0, &json!(4_102_444_800_u64));
    let lab = Lab::new("refresh-refused", &old, |_, _| {});
    let calls = tokio::join!(lab.call(), lab.call(), lab.call());
    for (status, body) in [calls.0, calls.1, calls.2] {
        assert!(status.contains("200"), "{status} {body}");
    }
    assert_eq!(lab.refreshes(), 1);
}

#[tokio::test]
async fn a_refresh_keeps_how_the_expiry_is_written() {
    for (n, old) in [
        json!(1_000),
        json!(1_577_836_800_000_u64),
        json!("1577836800"),
        json!("2020-01-01T00:00:00Z"),
        json!("2020-01-01T00:00:00.123456"),
        json!("2020-01-01T07:00:00+07:00"),
    ]
    .into_iter()
    .enumerate()
    {
        let lab = Lab::new(&format!("expiry-{n}"), &login(0, &old), |_, _| {});
        let (status, body) = lab.call().await;
        assert!(status.contains("200"), "{old}: {status} {body}");
        let new = lab.saved()["oauth"]["expiresAt"].clone();
        let shape = |v: &Value| {
            let kept = |c: char| if c.is_ascii_digit() { '0' } else { c };
            v.to_string().chars().map(kept).collect::<String>()
        };
        let same = shape(&new) == shape(&old) || (old == 1_000 && new.as_u64() > Some(1 << 30));
        assert!(new != old && same, "{old} became {new}");
        lab.call().await;
        assert_eq!(lab.refreshes(), 1, "{old} became {new}, read as expired");
    }
}

#[tokio::test]
async fn a_login_in_the_keychain_is_read_and_never_refreshed() {
    let file = login(0, &json!(1_000));
    let lab = Lab::new("refresh-keychain", &file, |provider, dir| {
        let item = dir.join("item.json");
        std::fs::write(&item, login(0, &json!(1_000)).to_string()).expect("item");
        provider.credentials = Some(CredentialsRecord {
            file: ".creds.json".into(),
            default_dir: ".alpha".into(),
            service: "alpha".into(),
            folder_hash: 8,
            keychain: vec!["cat".into(), item.display().to_string()],
            missing: 44,
        });
        let oauth = provider.proxy.as_mut().and_then(|p| p.oauth.as_mut());
        oauth.expect("oauth").keychain = true;
    });
    for _ in 0..2 {
        let (status, body) = lab.call().await;
        assert!(
            status.contains("401") && body.contains("keychain"),
            "{body}"
        );
    }
    assert_eq!(lab.refreshes(), 0);
    assert_eq!(lab.saved(), file);
    let direct = tokio::task::spawn_blocking({
        let port = lab.provider.proxy.clone().expect("proxy").upstream;
        move || {
            let url = format!("{port}/oauth/refresh");
            let data = r#"{"refresh_token":"rt-0"}"#;
            let args = ["-sS", "-d", data, &url];
            shed_core::runner::sync::run_timeout(
                "curl",
                args,
                None,
                &[],
                std::time::Duration::from_secs(10),
            )
        }
    });
    direct
        .await
        .expect("joined")
        .expect("the host's agent refreshed");
    let item = lab.dir.0.join("item.json");
    std::fs::write(item, login(1, &json!(4_102_444_800_u64)).to_string()).expect("item");
    let (status, body) = lab.call().await;
    assert!(status.contains("200"), "{status} {body}");
}

#[tokio::test]
async fn a_login_that_cannot_be_saved_is_not_refreshed() {
    use std::os::unix::fs::PermissionsExt as _;
    let old = login(0, &json!(1_000));
    let lab = Lab::new("refresh-readonly", &old, |_, _| {});
    let folder = lab.file().parent().expect("folder").to_owned();
    let mode = |m| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(m));
    mode(0o500).expect("chmod");
    let (status, body) = lab.call().await;
    mode(0o700).expect("chmod");
    assert!(
        status.contains("401") && body.contains("not refreshed"),
        "{body}"
    );
    assert_eq!((lab.refreshes(), lab.saved()), (0, old));
}

#[tokio::test]
async fn a_login_file_behind_a_link_is_refreshed_in_place() {
    let old = login(0, &json!(1_000));
    let lab = Lab::new("refresh-link", &old, |_, _| {});
    let shared = lab.dir.0.join("shared.json");
    std::fs::rename(lab.file(), &shared).expect("moved");
    std::os::unix::fs::symlink(&shared, lab.file()).expect("linked");
    let (status, body) = lab.call().await;
    assert!(status.contains("200"), "{status} {body}");
    assert!(lab.file().is_symlink());
    assert_eq!(lab.saved()["oauth"]["accessToken"], "at-1");
}

#[tokio::test]
async fn a_refused_setup_token_leaves_the_login_beside_it_in_use() {
    let good = login(0, &json!(1_000));
    let lab = Lab::new("refresh-setup", &good, |_, _| {});
    let token = Token::on_screen("setup-0", "setup").expect("a token");
    let id = lab.store.reading(&lab.provider, "one").id;
    lab.store
        .save_token(&lab.provider, "one", id.as_deref(), &token)
        .expect("saved");
    let (status, _) = lab.call().await;
    assert!(status.contains("401"), "{status}");
    let (status, body) = lab.call().await;
    assert!(status.contains("200"), "{status} {body}");
}

#[tokio::test]
async fn a_refresh_that_ends_late_leaves_the_login_that_is_there_by_then() {
    for replaced in [true, false] {
        let old = login(0, &json!(1_000));
        let lab = Lab::new(&format!("refresh-late-{replaced}"), &old, |_, _| {});
        let mut new = login(1, &json!(4_102_444_800_u64));
        new["who"] = "another login".into();
        let id = || lab.store.reading(&lab.provider, "one").id;
        let (first, file) = (id(), lab.file());
        let signers = Signers::beside(&lab.dir.0.join("state.json"));
        assert_eq!(signers.of(&lab.key), None, "no call yet");
        let store = Store::beside(&lab.dir.0.join("state.json"));
        let (provider, was, own) = (lab.provider.clone(), first.clone(), new.clone());
        *lab.meanwhile.lock().expect("lock") = Some(Box::new(move || {
            if replaced {
                let gone = store.remove(&provider, "one", was.as_deref());
                gone.expect("removed");
                add_account_file(&store, &provider, "one", ".creds.json", &own);
            } else {
                std::fs::write(file, own.to_string()).expect("a login on the host");
            }
        }));
        let (status, body) = lab.call().await;
        assert_eq!(lab.saved(), new, "replaced: {replaced}");
        assert!(status.contains("200"), "{status} {body}");
        assert_eq!(lab.refreshes(), 1);
        assert_eq!(id() != first, replaced);
        assert_eq!(signers.of(&lab.key), id(), "who signed its last call");
    }
}
