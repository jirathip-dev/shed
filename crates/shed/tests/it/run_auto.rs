use std::io::BufRead as _;
use std::path::Path;

use crate::agent::FAKE;
use crate::common::{Server, ok, shed, temp_dir};
use serde_json::{Value, json};
use shed_client::Conn;
use shed_host::Paths;
use shed_host::proto::{EventsParams, Method};

const RECORD: &str = "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\n\
                      status = \"echo in\"\nlimit = [\"hit your limit\"]\nresets = [\"resets \"]\n\
                      session_files = [\"projects/*/{session}.jsonl\"]\n";

fn serve_fake(dir: &Path) -> Server {
    let providers = Paths::in_dir(dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    std::fs::write(providers.join("fake.toml"), RECORD).expect("write the record");
    Server::start(dir)
}

fn add(dir: &Path, name: &str) {
    ok(dir, &["account", "add", "fake", name]);
    ok(dir, &["account", "status", "fake", name]);
}

fn steered_lane(dir: &Path) {
    let run = ["run", "--name", "l", "--acp", "fake", "--account", "auto"];
    let fake = ["--", FAKE, "--unique", "--steer", "--history"];
    let history = dir.join("h.jsonl");
    let history = [history.to_str().expect("utf-8")];
    ok(dir, &[&run[..], &fake, &history].concat());
}

fn json_of(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&ok(dir, args)).expect("JSON")
}

#[test]
fn a_lane_on_auto_moves_to_the_next_account_on_a_limit_and_goes_on() {
    let dir = temp_dir("account-auto");
    let _server = serve_fake(&dir);
    let refused = shed(
        &dir,
        &["run", "--acp", "fake", "--account", "auto", "--", "true"],
    );
    let err = String::from_utf8_lossy(&refused.stderr);
    assert!(err.contains("NO_ACCOUNT"), "default is never picked: {err}");
    for name in ["b", "a"] {
        ok(&dir, &["account", "add", "fake", name]);
        ok(&dir, &["account", "status", "fake", name]);
    }
    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let params = EventsParams {
        labels: [("run".to_owned(), "auto".to_owned())].into(),
        since: Some(0),
    };
    let _: Value = client.call(Method::Events, &params).expect("events");
    let history = dir.join("history.jsonl");
    let run = ["run", "--name", "l", "--label", "run=auto", "--acp", "fake"];
    let cmd = ["--account", "auto", "--", FAKE];
    let fake = ["--unique", "--history", history.to_str().expect("utf-8")];
    ok(&dir, &[&run[..], &cmd, &fake].concat());
    ok(
        &dir,
        &[
            "wait",
            "l",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    assert_eq!(json_of(&dir, &["get", "l"])["account"], json!("a"));
    ok(&dir, &["send", "l", "account limit"]);
    let (reader, _writer) = client.split();
    let timeout = Some(shed_host::clock::PATIENCE);
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    let (mut switched, mut prompts) = (None, Vec::new());
    for line in reader.lines() {
        let event: Value = serde_json::from_str(&line.expect("an event line")).expect("JSON");
        match event["event"].as_str() {
            Some("account") => switched = Some((event["was"].clone(), event["account"].clone())),
            Some("turn") => prompts.push(event["prompt"].as_str().unwrap_or_default().to_owned()),
            Some("reply") if prompts.len() == 2 => break,
            _ => {}
        }
    }
    assert_eq!(switched, Some((json!("a"), json!("b"))));
    assert_eq!(prompts.first().map(String::as_str), Some("account limit"));
    assert!(
        prompts[1].contains("moved this session to another account"),
        "{prompts:?}"
    );
    ok(&dir, &["wait", "l", "--until", "done", "--timeout", "60"]);
    ok(&dir, &["send", "l", "account"]);
    ok(&dir, &["wait", "l", "--output", "on b,", "--timeout", "60"]);
    let read = ok(&dir, &["read", "l"]);
    assert!(read.contains("on b, session file: yes"), "{read}");
    assert_eq!(json_of(&dir, &["get", "l"])["account"], json!("b"));
    let want = [
        (json!("default"), json!("signed_in"), json!(0)),
        (json!("b"), json!("signed_in"), json!(1)),
        (json!("a"), json!("switched"), json!(0)),
    ];
    let mut listed = Value::Null;
    crate::common::eventually(
        "the limit on a, which serve records beside the move",
        || {
            listed = json_of(&dir, &["account", "ls", "fake", "--json"]);
            let all = listed.as_array().expect("a list").iter();
            let shown = all.map(|a| (&a["name"], &a["flow"]["state"], &a["runs"]));
            shown.eq(want.iter().map(|(name, state, runs)| (name, state, runs)))
        },
    );
    assert!(listed[2]["limited_until"].is_u64(), "{listed}");
    ok(&dir, &["send", "l", "account limit"]);
    ok(
        &dir,
        &["wait", "l", "--until", "rate-limited", "--timeout", "60"],
    );
    let get = |dir: &Path| json_of(dir, &["get", "l"]);
    crate::common::eventually("the first reset in the note", || {
        let note = get(&dir)["reported"]["note"].as_str().map(str::to_owned);
        note.is_some_and(|n| n.contains("every account is limited; the first resets at"))
    });
    assert_eq!(get(&dir)["account"], json!("b"));
}

#[test]
fn a_steered_message_moves_a_limited_lane_to_a_free_account_and_starts_its_turn_there() {
    let dir = temp_dir("auto-steer");
    let _server = serve_fake(&dir);
    let add = |name: &str| add(&dir, name);
    add("a");
    steered_lane(&dir);
    let wait = |until: &[&str]| ok(&dir, &[&["wait", "l", "--timeout", "60"], until].concat());
    wait(&["--output", "ACP session ready"]);
    ok(&dir, &["send", "l", "account limit"]);
    wait(&["--until", "rate-limited"]);
    crate::common::eventually("the limit on a", || {
        let listed = json_of(&dir, &["account", "ls", "fake", "--json"]);
        let mut all = listed.as_array().expect("a list").iter();
        all.any(|a| a["name"] == "a" && a["limited_until"].is_u64())
    });
    add("c");
    let said = ok(&dir, &["send", "--steer", "l", "account"]);
    assert_eq!(said, "l started a new turn\n");
    wait(&["--output", "on c, session file: yes"]);
    wait(&["--until", "done"]);
    assert_eq!(json_of(&dir, &["get", "l"])["account"], json!("c"));
}

#[test]
fn bug_978_a_message_whose_move_fails_is_kept_and_said_not_to_be_delivered() {
    let dir = temp_dir("auto-blocked");
    let _server = serve_fake(&dir);
    let add = |name: &str| add(&dir, name);
    add("a");
    steered_lane(&dir);
    let wait = |until: &[&str]| ok(&dir, &[&["wait", "l", "--timeout", "60"], until].concat());
    wait(&["--output", "ACP session ready"]);
    ok(&dir, &["send", "l", "account limit"]);
    wait(&["--until", "rate-limited"]);
    let account = |name: &str| {
        let listed = json_of(&dir, &["account", "ls", "fake", "--json"]);
        let mut all = listed.as_array().expect("a list").iter();
        all.find(|a| a["name"] == name).expect("listed").clone()
    };
    crate::common::eventually("the limit on a", || account("a")["limited_until"].is_u64());
    add("c");
    let folder = account("c")["folder"]
        .as_str()
        .expect("a folder")
        .to_owned();
    std::fs::write(Path::new(&folder).join("projects"), "").expect("block the folder");
    ok(&dir, &["send", "l", "MY-MESSAGE"]);
    let kept = ">> MY-MESSAGE (not delivered: moving the session to c";
    crate::common::eventually("the message in the transcript", || {
        ok(&dir, &["read", "l"]).contains(kept)
    });
    crate::common::eventually("the note says so", || {
        let reported = json_of(&dir, &["get", "l"])["reported"].clone();
        let note = reported["note"].as_str().unwrap_or_default();
        reported["state"] == "rate-limited"
            && note.starts_with("moving the session to c")
            && note.ends_with("; the message was not delivered")
    });
    let steered = shed(&dir, &["send", "--steer", "l", "MY-STEER"]);
    let said = String::from_utf8_lossy(&steered.stderr);
    assert!(!steered.status.success(), "no new turn: {steered:?}");
    assert!(said.contains("moving the session to c"), "{said}");
    std::fs::remove_file(Path::new(&folder).join("projects")).expect("free the folder");
    ok(&dir, &["send", "l", "account"]);
    wait(&["--output", "on c, session file: yes"]);
    assert_eq!(json_of(&dir, &["get", "l"])["account"], json!("c"));
}

fn start(dir: &Path, name: &str, account: &str) {
    let run = ["run", "--name", name, "--acp", "fake", "--account", account];
    ok(dir, &[&run[..], &["--", FAKE, "--unique"]].concat());
    let ready = [
        "wait",
        name,
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(dir, &ready);
}

#[test]
fn a_session_s_auth_error_marks_its_account_signed_out_and_auto_skips_it() {
    let dir = temp_dir("account-auth");
    let server = serve_fake(&dir);
    for name in ["a", "b"] {
        ok(&dir, &["account", "add", "fake", name]);
        ok(&dir, &["account", "status", "fake", name]);
    }
    ok(&dir, &["account", "use", "fake", "a"]);
    start(&dir, "l", "auto");
    start(&dir, "x", "a");
    assert_eq!(json_of(&dir, &["get", "l"])["account"], json!("a"));
    ok(&dir, &["send", "l", "unauth"]);
    ok(&dir, &["wait", "l", "--until", "error", "--timeout", "60"]);
    let a = || {
        let listed = json_of(&dir, &["account", "ls", "fake", "--json"]);
        let all = listed.as_array().expect("a list").clone();
        all.into_iter()
            .find(|a| a["name"] == "a")
            .expect("a listed")
    };
    crate::common::eventually("a marked signed out", || {
        a()["flow"]["state"] == "signed_out"
    });
    let line = a()["line"].as_str().unwrap_or_default().to_owned();
    assert!(line.starts_with("auth required (session l, "), "{line}");
    start(&dir, "m", "auto");
    assert_eq!(json_of(&dir, &["get", "m"])["account"], json!("b"));
    let x = json_of(&dir, &["get", "x"]);
    assert_eq!(
        (&x["account"], &x["flow"]["state"]),
        (&json!("a"), &json!("running"))
    );
    assert_ne!(x["reported"]["state"], json!("error"), "{x}");
    let kept = || {
        let text = std::fs::read_to_string(dir.join("accounts/accounts.json"));
        serde_json::from_str::<Value>(&text.expect("read")).expect("JSON")
    };
    assert!(kept()["fake/a"]["unauthed"].is_object(), "{}", kept());
    server.1.advance(std::time::Duration::from_mins(2));
    crate::common::eventually("a checked again with no call to the server", || {
        kept()["fake/a"]["unauthed"].is_null()
    });
    assert_eq!(a()["flow"]["state"], "signed_in");
    start(&dir, "n", "auto");
    assert_eq!(json_of(&dir, &["get", "n"])["account"], json!("a"));
}
