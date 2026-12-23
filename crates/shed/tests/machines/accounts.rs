use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::{EventsParams, Method, RpcError};

use super::{linked, shed_on};
use crate::common::{self, Server, temp_dir};

const TOKEN: &str = "sk-fake-oat01-Zq7xK2mP9vL4nR8tW3yB6cD1fG5hJ0kA";
const STATE: &str = "Wq8yK3mP0vL5nR9tX4zB7cD2fG6hJ1kB";

fn record() -> String {
    let link = format!("https://fake.example/oauth?state={STATE}");
    let (head, tail) = TOKEN.split_at(20);
    format!(
        "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\n\
         status = \"test -f \\\"$FAKE_HOME/in\\\" && echo signed in\"\n\
         login = \"open '{link}'; read c; [ \\\"$c\\\" = right-code ] && touch \\\"$FAKE_HOME/in\\\"\"\n\
         [token]\ncommand = \"printf 'Your token:\\\\n\\\\n  %s%s\\\\n\\\\nStore it safely.\\\\n' {head} {tail}\"\n\
         prefix = \"sk-fake-oat\"\ndays = 365\n\
         [remote_login]\nlink = \"https://fake.example/oauth\"\nanswer = \"paste\"\n"
    )
}

fn setup(name: &str) -> (PathBuf, (Server, Server)) {
    let root = temp_dir(name);
    let providers = Paths::in_dir(&root.join("remote")).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    std::fs::write(providers.join("fake.toml"), record()).expect("the record");
    let servers = linked(&root);
    (root, servers)
}

fn shed(root: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = shed_on(root, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("shed runs");
    let mut input = child.stdin.take().expect("stdin");
    input.write_all(stdin.as_bytes()).expect("stdin");
    drop(input);
    child.wait_with_output().expect("shed ends")
}

fn ok(root: &Path, args: &[&str]) -> String {
    let out = shed(root, args, "");
    let text = text(&out);
    assert!(out.status.success(), "shed {args:?}: {text}");
    text
}

fn text(out: &Output) -> String {
    let (stdout, stderr) = (&out.stdout, &out.stderr);
    format!(
        "{}{}",
        String::from_utf8_lossy(stdout),
        String::from_utf8_lossy(stderr)
    )
}

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => files(&path, found),
            Ok(t) if t.is_file() => found.push(path),
            _ => {}
        }
    }
}

fn events(dir: &Path) -> String {
    let mut client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let params = EventsParams {
        since: Some(0),
        ..EventsParams::default()
    };
    let _: Value = client.call(Method::Events, &params).expect("events");
    let (reader, _writer) = client.split();
    let idle = Some(Duration::from_secs(2));
    reader.get_ref().set_read_timeout(idle).expect("timeout");
    reader
        .lines()
        .map_while(Result::ok)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn account_calls_on_a_linked_machine_act_on_its_accounts_only() {
    let (root, _servers) = setup("acct-on");
    let added = ok(
        &root,
        &["--json", "--on", "box", "account", "add", "fake", "work"],
    );
    let added: Value = serde_json::from_str(&added).expect("JSON");
    assert_eq!(
        (&added["provider"], &added["name"]),
        (&json!("fake"), &json!("work"))
    );
    assert!(root.join("remote/accounts/fake/work").is_dir());
    assert!(!root.join("local/accounts/fake").exists());
    let there = ok(&root, &["--json", "--on", "box", "account", "ls", "fake"]);
    let there: Value = serde_json::from_str(&there).expect("JSON");
    let names: Vec<_> = there
        .as_array()
        .expect("a list")
        .iter()
        .map(|a| &a["name"])
        .collect();
    assert!(names.contains(&&json!("work")), "{there}");
    let here = ok(&root, &["--json", "account", "ls", "fake"]);
    assert_eq!(
        serde_json::from_str::<Value>(&here).expect("JSON"),
        json!([])
    );
    let status = ok(
        &root,
        &["--json", "--on", "box", "account", "status", "fake", "work"],
    );
    let status: Value = serde_json::from_str(&status).expect("JSON");
    assert_eq!(status["flow"]["state"], "signed_out", "{status}");
    let ends = [
        "--on",
        "box",
        "account",
        "set",
        "fake",
        "work",
        "--ends",
        "2099-01-01",
    ];
    assert!(ok(&root, &ends).contains("2099-01-01"));
    let refused = shed(
        &root,
        &["--on", "box", "account", "use", "fake", "work"],
        "",
    );
    assert!(text(&refused).contains("signed"), "{}", text(&refused));
    ok(&root, &["--on", "box", "account", "use", "fake", "--clear"]);
    ok(&root, &["--on", "box", "account", "rm", "fake", "work"]);
    assert!(!root.join("remote/accounts/fake/work").exists());
}

#[test]
fn a_token_login_on_a_linked_machine_saves_it_there_and_shows_it_nowhere() {
    let (root, _servers) = setup("acct-tok");
    ok(&root, &["--on", "box", "account", "add", "fake", "work"]);
    let shown = ok(
        &root,
        &["--on", "box", "account", "login", "fake", "work", "--token"],
    );
    assert!(!shown.contains(TOKEN), "{shown}");
    let saved = root.join("remote/accounts/fake/work.token");
    common::eventually("the saved token", || saved.exists());
    assert_eq!(std::fs::read_to_string(&saved).expect("the token"), TOKEN);
    let read = ok(&root, &["--on", "box", "read", "login-fake-work"]);
    assert!(!read.contains(TOKEN), "{read}");
    let mut found = Vec::new();
    files(&root, &mut found);
    for file in found.iter().filter(|f| **f != saved) {
        let bytes = std::fs::read(file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let at = text.find(TOKEN).map(|i| &text[i.saturating_sub(300)..i]);
        assert!(at.is_none(), "the token is in {}: {at:?}", file.display());
    }
    for side in ["local", "remote"] {
        let seen = events(&root.join(side));
        assert!(seen.contains("login-fake-work"), "{side}: {seen}");
        assert!(!seen.contains(TOKEN), "{side}: {seen}");
    }
}

#[test]
fn a_browser_login_on_a_linked_machine_hands_the_link_back_and_takes_the_answer_there() {
    let (root, _servers) = setup("acct-web");
    ok(&root, &["--on", "box", "account", "add", "fake", "work"]);
    let args = [
        "--on", "box", "account", "login", "fake", "work", "--remote",
    ];
    let out = shed(&root, &args, "right-code\n");
    let shown = text(&out);
    assert!(out.status.success(), "{shown}");
    let link = format!("Open on any device: https://fake.example/oauth?state={STATE}");
    assert!(shown.contains(&link), "{shown}");
    assert!(shown.contains("signed_in"), "{shown}");
    assert!(
        root.join("remote/accounts/fake/work/in").exists(),
        "{shown}"
    );
    assert!(!root.join("local/accounts").exists());
}

#[test]
fn agents_on_a_linked_machine_lists_and_matches_its_records() {
    let (root, _servers) = setup("agents-on");
    let there = ok(&root, &["--json", "--on", "box", "agents"]);
    let there: Value = serde_json::from_str(&there).expect("JSON");
    let ids = |list: &Value| {
        let list = list.as_array().expect("a list").iter();
        list.map(|a| a["id"].clone()).collect::<Vec<_>>()
    };
    assert!(ids(&there).contains(&json!("fake")), "{there}");
    let here: Value = serde_json::from_str(&ok(&root, &["--json", "agents"])).expect("JSON");
    assert!(!ids(&here).contains(&json!("fake")), "{here}");
    let mut client = Conn::connect(&Paths::in_dir(&root.join("local")).socket).expect("connect");
    let matched: Value = client
        .call(
            Method::AgentsMatch,
            &json!({"id": "fake", "text": "x", "machine": "box"}),
        )
        .expect("agents.match on box");
    assert_eq!(
        matched,
        json!({"limit": null, "resets": null, "auth": null})
    );
    let listed: Value = client
        .call(Method::Agents, &json!({"machine": "box"}))
        .expect("agents on box");
    assert_eq!(ids(&listed), ids(&there));
}

#[test]
fn an_unknown_machine_gives_the_error_run_gives() {
    let (root, _servers) = setup("acct-nope");
    let mut client = Conn::connect(&Paths::in_dir(&root.join("local")).socket).expect("connect");
    let mut refused = |method, params: Value| {
        let err = client
            .call::<_, Value>(method, &params)
            .expect_err("no such machine");
        match err {
            shed_client::Error::Rpc(e) => e,
            other => panic!("{other}"),
        }
    };
    let run: RpcError = refused(Method::Run, json!({"cmd": ["true"], "machine": "nope"}));
    let account = json!({"provider": "fake", "name": "work", "machine": "nope"});
    let calls = [
        (Method::AccountLs, json!({"machine": "nope"})),
        (Method::AccountStatus, account.clone()),
        (Method::AccountAdd, account.clone()),
        (Method::AccountLogin, account.clone()),
        (
            Method::AccountAnswer,
            json!({"provider": "fake", "name": "work", "answer": "x", "machine": "nope"}),
        ),
        (
            Method::AccountUse,
            json!({"provider": "fake", "machine": "nope"}),
        ),
        (Method::AccountRm, account),
        (Method::Agents, json!({"machine": "nope"})),
        (
            Method::AgentsMatch,
            json!({"id": "fake", "text": "x", "machine": "nope"}),
        ),
    ];
    for (method, params) in calls {
        assert_eq!(refused(method, params), run, "{method:?}");
    }
}
