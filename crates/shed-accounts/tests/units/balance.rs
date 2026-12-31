use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use shed_accounts::{Store, check};
use shed_core::clock;
use shed_proto::flow::account::State;
use shed_proto::{AccountAdd, BalanceProbe, ErrorCode, Money, Provider, Tokens};

use crate::support::{Temp, removed};

const KEY: &str = "sk-fake-balance-0123456789abcdef";

type Seen = Arc<Mutex<Vec<String>>>;

type Answer = Arc<Mutex<&'static str>>;

fn head(conn: &TcpStream) -> String {
    let mut reader = BufReader::new(conn.try_clone().expect("clone"));
    let mut head = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).expect("a line");
        if line.trim().is_empty() {
            return head;
        }
        head += &line;
    }
}

fn answer(conn: &mut TcpStream, status: &str, total: &str) {
    let body = format!(
        r#"{{"is_available":true,"balance_infos":[{{"currency":"CNY","total_balance":"{total}"}}]}}"#
    );
    let answer = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    conn.write_all(answer.as_bytes()).expect("answered");
}

fn provider_api(status: Answer, total: Answer) -> (u16, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = listener.local_addr().expect("addr").port();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut conn in listener.incoming().map_while(Result::ok) {
            kept.lock().expect("seen").push(head(&conn));
            let total = *total.lock().expect("total");
            answer(&mut conn, *status.lock().expect("status"), total);
        }
    });
    (port, seen)
}

fn record(port: u16) -> Provider {
    Provider {
        agent: "fake".into(),
        token_var: Some("FAKE_API_KEY".into()),
        balance: Some(Box::new(BalanceProbe {
            url: format!("http://127.0.0.1:{port}/user/balance"),
            auth: "Authorization: Bearer {token}".into(),
            currency: vec!["balance_infos".into(), 0.into(), "currency".into()],
            total: vec!["balance_infos".into(), 0.into(), "total_balance".into()],
            fresh: 600,
        })),
        ..Provider::default()
    }
}

fn add(name: &str, token_file: Option<PathBuf>, folder: Option<PathBuf>) -> AccountAdd {
    AccountAdd {
        provider: "fake".into(),
        name: name.into(),
        folder,
        token_file,
        machine: None,
    }
}

#[tokio::test]
async fn a_key_only_account_reads_its_balance_and_shows_no_key() {
    let dir = Temp::new("balance-read");
    let status = Arc::new(Mutex::new("200 OK"));
    let (port, seen) = provider_api(Arc::clone(&status), Arc::new(Mutex::new("42.50")));
    let provider = record(port);
    let store = Store::beside(&dir.0.join("state.json"));
    let file = dir.0.join("work.token");
    std::fs::write(&file, KEY).expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("chmod");

    for refused in [
        add("work", None, None),
        add("work", Some(file.clone()), Some(dir.0.clone())),
    ] {
        let err = store.add(&provider, &refused).expect_err("only a key");
        assert_eq!(err.code, ErrorCode::InvalidParams.code(), "{}", err.message);
    }
    let added = store
        .add(&provider, &add("work", Some(file), None))
        .expect("added");
    assert_eq!(
        (added.folder.clone(), added.flow.as_ref().map(|f| f.state)),
        (None, Some(State::SignedIn))
    );
    assert!(!dir.0.join("accounts/fake/work").exists());
    assert!(check::stale(&provider, &added, 0));

    let read = check::status(&store, &provider, "work", "/".as_ref())
        .await
        .expect("status");
    let balance = read.balance.clone().expect("a balance");
    assert_eq!((balance.currency.as_str(), balance.total), ("CNY", 42.5));
    assert_eq!(Some(balance.read_at), read.checked_at);
    assert!(!check::stale(&provider, &read, balance.read_at + 599));
    assert!(check::stale(&provider, &read, balance.read_at + 600));
    let up = seen.lock().expect("seen").clone();
    assert_eq!(up.len(), 1);
    assert!(up[0].starts_with("GET /user/balance"), "{}", up[0]);
    assert!(
        up[0].contains(&format!("Authorization: Bearer {KEY}")),
        "{}",
        up[0]
    );

    let listed = store.ls(&provider);
    assert_eq!(listed, vec![read]);
    let shown = serde_json::to_string(&listed).expect("json");
    let kept = std::fs::read_to_string(dir.0.join("accounts/accounts.json")).expect("kept");
    assert!(
        shown.contains("42.5") && kept.contains("42.5"),
        "{shown} {kept}"
    );
    assert!(
        !shown.contains(KEY) && !kept.contains(KEY),
        "{shown} {kept}"
    );

    *status.lock().expect("status") = "401 Unauthorized";
    let refused = check::status(&store, &provider, "work", "/".as_ref())
        .await
        .expect("status");
    assert!(refused.token.is_some_and(|t| t.rejected), "{refused:?}");
    assert_eq!(refused.flow.map(|f| f.state), Some(State::SignedOut));
    assert_eq!(refused.balance.map(|b| b.total), Some(42.5));
    check::status(&store, &provider, "work", "/".as_ref())
        .await
        .expect("status");
    assert_eq!(
        seen.lock().expect("seen").len(),
        2,
        "a rejected key is not sent again"
    );

    removed(&store, &provider);
    assert!(store.ls(&provider).is_empty());
}

fn key_account(dir: &Temp, provider: &Provider, key: &str) -> Store {
    let store = Store::beside(&dir.0.join("state.json"));
    let file = dir.0.join("work.token");
    std::fs::write(&file, key).expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    store
        .add(provider, &add("work", Some(file), None))
        .expect("added");
    store
}

#[tokio::test]
async fn with_no_tokens_reported_the_months_cost_is_the_balances_drops() {
    let dir = Temp::new("balance-drop");
    let total = Arc::new(Mutex::new("5.57"));
    let (port, _) = provider_api(Arc::new(Mutex::new("200 OK")), Arc::clone(&total));
    let provider = record(port);
    let store = key_account(&dir, &provider, KEY);
    let status = || check::status(&store, &provider, "work", "/".as_ref());
    let cost = |a: &shed_proto::Account| {
        let spend = serde_json::to_value(&a.spend).expect("json");
        format!("{:.2}", spend["cost"]["amount"].as_f64().unwrap_or(-1.0))
    };
    let source = |a: &shed_proto::Account| a.spend.as_ref().map(|s| s.source);
    let today = check::today();
    assert_eq!(status().await.expect("status").spend, None);
    let own = Money {
        amount: 0.15,
        currency: "CNY".into(),
    };
    let none = Tokens::default();
    let id = store.reading(&provider, "work").id;
    store
        .spent(
            &provider,
            "work",
            id.as_deref(),
            ("key-acp", &today),
            none,
            Some(own),
        )
        .expect("spent");
    for (now, want) in [
        ("5.37", "0.20"),
        ("5.37", "0.20"),
        ("6.00", "0.20"),
        ("5.70", "0.50"),
    ] {
        *total.lock().expect("total") = now;
        let read = status().await.expect("status");
        assert_eq!(cost(&read), want, "at {now}");
        assert_eq!(source(&read), Some(shed_proto::SpendSource::Balance));
    }
    let used = Tokens {
        input: 1000,
        ..Tokens::default()
    };
    store
        .spent(
            &provider,
            "work",
            id.as_deref(),
            ("key-acp", &today),
            used,
            None,
        )
        .expect("spent");
    let read = store.account(&provider, "work").expect("account");
    assert_eq!(read.spend.as_ref().map(|s| s.tokens), Some(used));
    assert_eq!(source(&read), Some(shed_proto::SpendSource::Usage));
}

#[tokio::test]
async fn a_late_answer_for_a_removed_or_replaced_key_reaches_no_later_one() {
    const OTHER: &str = "sk-fake-another-0123456789";
    for (answer, key, replaced) in [
        ("401 Unauthorized", OTHER, true),
        ("401 Unauthorized", KEY, true),
        ("200 OK", OTHER, true),
        ("401 Unauthorized", OTHER, false),
        ("200 OK", OTHER, false),
    ] {
        let case = format!("{answer}, removed: {replaced}");
        let dir = Temp::new("balance-late");
        let (status, total) = (Arc::new(Mutex::new("200 OK")), Arc::new(Mutex::new("5.00")));
        let (port, seen) = provider_api(Arc::clone(&status), Arc::clone(&total));
        let provider = record(port);
        let store = key_account(&dir, &provider, KEY);
        let check = || check::status(&store, &provider, "work", "/".as_ref());
        check().await.expect("status");
        *status.lock().expect("status") = answer;
        let (held, ready) = tokio::sync::oneshot::channel();
        let swap = {
            let (provider, total) = (provider.clone(), Arc::clone(&total));
            let store = Store::beside(&dir.0.join("state.json"));
            let file = dir.0.join("work.token");
            tokio::task::spawn_blocking(move || {
                let mut total = total.lock().expect("total");
                held.send(()).expect("waited for");
                let asked = || seen.lock().expect("seen").len() == 2;
                assert!(clock::poll(clock::PATIENCE, asked), "it never asked");
                if replaced {
                    removed(&store, &provider);
                }
                std::fs::write(&file, key).expect("write");
                store
                    .add(&provider, &add("work", Some(file), None))
                    .expect("added again");
                *total = "3.00";
            })
        };
        ready.await.expect("held");
        let read = check().await.expect("status");
        swap.await.expect("swapped");
        assert_eq!(read, store.account(&provider, "work").expect("account"));
        let state = read.flow.as_ref().map(|f| f.state);
        assert_eq!(state, Some(State::SignedIn), "{case}: {read:?}");
        assert!(read.token.is_some_and(|t| !t.rejected), "{case}");
        assert_eq!((read.balance, read.spend), (None, None), "{case}");
        assert_eq!(read.checked_at, None, "{case}");
        *status.lock().expect("status") = "200 OK";
        let own = check().await.expect("status");
        assert_eq!(own.balance.map(|b| b.total), Some(3.0), "{case}");
        assert_eq!(own.spend, None, "{case}: the old key's balance was its");
    }
}

struct Overtaken {
    port: u16,
    older_asked: tokio::sync::oneshot::Receiver<()>,
    go: std::sync::mpsc::Sender<()>,
    server: std::thread::JoinHandle<()>,
}

type Told = (&'static str, &'static str);

fn overtaken(first: Option<&'static str>, late: Told, last: Told) -> Overtaken {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = listener.local_addr().expect("addr").port();
    let (asked, older_asked) = tokio::sync::oneshot::channel();
    let (go, newer_done) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let next = || {
            let (conn, _) = listener.accept().expect("a call");
            head(&conn);
            conn
        };
        if let Some(total) = first {
            answer(&mut next(), "200 OK", total);
        }
        let mut older = next();
        asked.send(()).expect("waited for");
        answer(&mut next(), "200 OK", "3.00");
        newer_done.recv().expect("the newer check ended");
        answer(&mut older, late.0, late.1);
        answer(&mut next(), last.0, last.1);
    });
    Overtaken {
        port,
        older_asked,
        go,
        server,
    }
}

#[tokio::test]
async fn an_older_check_answered_last_brings_no_balance_back_and_counts_no_drop_twice() {
    let dir = Temp::new("balance-overtaken");
    let Overtaken {
        port,
        older_asked,
        go,
        server,
    } = overtaken(Some("5.00"), ("200 OK", "4.00"), ("200 OK", "3.00"));
    let provider = record(port);
    let store = key_account(&dir, &provider, KEY);
    let check = async || {
        let read = check::status(&store, &provider, "work", "/".as_ref()).await;
        let read = read.expect("status");
        let spend = serde_json::to_value(&read.spend).expect("json");
        let cost = spend
            .pointer("/cost/amount")
            .and_then(serde_json::Value::as_f64);
        (read.balance.map(|b| b.total), cost)
    };
    assert_eq!(check().await, (Some(5.0), None));
    let once = (Some(3.0), Some(2.0));
    let newer = async {
        older_asked.await.expect("the older check asked");
        assert_eq!(check().await, once);
        go.send(()).expect("the server waits");
    };
    let (older, ()) = tokio::join!(check(), newer);
    assert_eq!(older, once, "the older answer counted");
    assert_eq!(check().await, once, "a drop counted twice");
    server.join().expect("served");
}

#[tokio::test]
async fn an_older_check_refused_last_leaves_the_key_a_newer_one_was_answered_on() {
    let dir = Temp::new("balance-refused-late");
    let Overtaken {
        port,
        older_asked,
        go,
        server,
    } = overtaken(
        None,
        ("401 Unauthorized", "0.00"),
        ("401 Unauthorized", "0.00"),
    );
    let provider = record(port);
    let store = key_account(&dir, &provider, KEY);
    let check = async || {
        let read = check::status(&store, &provider, "work", "/".as_ref()).await;
        let read = read.expect("status");
        (
            read.token.map(|t| t.rejected),
            read.balance.map(|b| b.total),
        )
    };
    let newer = async {
        older_asked.await.expect("the older check asked");
        assert_eq!(check().await, (Some(false), Some(3.0)));
        go.send(()).expect("the server waits");
    };
    let (older, ()) = tokio::join!(check(), newer);
    assert_eq!(older, (Some(false), Some(3.0)), "the older refusal counted");
    assert_eq!(check().await.0, Some(true), "a refusal of its own turn");
    server.join().expect("served");
}

#[tokio::test]
async fn a_key_saved_over_one_its_first_check_refused_is_due_at_once() {
    let dir = Temp::new("balance-first-refused");
    let (status, total) = (
        Arc::new(Mutex::new("401 Unauthorized")),
        Arc::new(Mutex::new("3.00")),
    );
    let (port, _) = provider_api(Arc::clone(&status), Arc::clone(&total));
    let provider = record(port);
    let store = key_account(&dir, &provider, KEY);
    let check = || check::status(&store, &provider, "work", "/".as_ref());
    let refused = check().await.expect("status");
    let at = refused.checked_at.expect("a refusal is an answer");
    assert!(!check::stale(&provider, &refused, at));
    key_account(&dir, &provider, KEY);
    let same = store.account(&provider, "work").expect("account");
    assert_eq!(same.checked_at, Some(at), "the same key was checked");
    key_account(&dir, &provider, "sk-fake-another-0123456789");
    let next = store.account(&provider, "work").expect("account");
    assert_eq!((next.checked_at, next.retry_at), (None, None));
    assert!(check::stale(&provider, &next, at), "it was never checked");
    *status.lock().expect("status") = "503 Unavailable";
    *total.lock().expect("total") = "none";
    let failed = check().await.expect("status");
    assert!(failed.retry_at.is_some(), "{failed:?}");
    key_account(&dir, &provider, "sk-fake-a-third-0123456789");
    let third = store.account(&provider, "work").expect("account");
    assert_eq!(third.retry_at, None, "it waits for the old key's retry");
}

#[tokio::test]
async fn a_balance_that_is_no_number_leaves_the_last_one_and_the_store_readable() {
    let dir = Temp::new("balance-nan");
    let total = Arc::new(Mutex::new("5.57"));
    let (port, _) = provider_api(Arc::new(Mutex::new("200 OK")), Arc::clone(&total));
    let provider = record(port);
    let store = key_account(&dir, &provider, KEY);
    for now in ["5.57", "NaN", "inf", "-inf"] {
        *total.lock().expect("total") = now;
        let read = check::status(&store, &provider, "work", "/".as_ref()).await;
        let read = read.expect("status");
        assert_eq!(read.balance.map(|b| b.total), Some(5.57), "at {now}");
        assert_eq!(read.spend, None, "at {now}");
        let again = add("work", Some(dir.0.join("work.token")), None);
        store.add(&provider, &again).expect("the store is readable");
    }
}
