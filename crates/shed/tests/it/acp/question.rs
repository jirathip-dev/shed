use std::path::Path;

use serde_json::{Value, json};
use shed_client::{Calls as _, Conn};
use shed_host::Paths;
use shed_host::proto::{AnswerAction, AnswerParams, Applied, Method, SetParams, Setting};

use super::{events_until, first_turn, ok, ready, reported, shed, stop, until};
use crate::agent::FAKE;
use crate::common::{Server, Shed, eventually, temp_dir};

const SECRET: &str = "my cat is called Tom";

fn start(dir: &Path, name: &str, flags: &[&str], agent: &[&str]) {
    let label = format!("run={name}");
    let run = ["run", "--name", name, "--label", &label, "--acp", "fake"];
    ok(dir, &[&run[..], flags, &["--", FAKE], agent].concat());
    ready(dir, name);
}

fn blocked(dir: &Path, name: &str) {
    let wait = ["wait", name, "--until", "blocked", "--kind", "question"];
    let out = ok(dir, &[&wait[..], &["--timeout", "60"]].concat());
    assert_eq!(out, format!("{name} blocked\n"));
}

fn open(dir: &Path, name: &str) -> Vec<Value> {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    let open = info["session"]["questions"].as_array().cloned();
    open.unwrap_or_default()
}

fn ids(dir: &Path, name: &str) -> Vec<String> {
    let id = |q: Value| q["id"].as_str().expect("an id").to_owned();
    open(dir, name).into_iter().map(id).collect()
}

fn closings(dir: &Path, name: &str, want: usize) -> Vec<Value> {
    let seen = std::cell::Cell::new(0);
    let lines = events_until(dir, name, |e| {
        seen.set(seen.get() + usize::from(e["event"] == "question_closed"));
        seen.get() == want
    });
    let events = lines.iter().map(|l| serde_json::from_str(l).expect("JSON"));
    events
        .filter(|e: &Value| e["event"] == "question_closed")
        .map(|e| json!([e["id"], e["outcome"], e.get("fields")]))
        .collect()
}

fn refused(dir: &Path, args: &[&str], why: &str) {
    let out = shed(dir, args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains(why),
        "{args:?}: {err}"
    );
}

fn said(dir: &Path, name: &str) -> String {
    until(dir, name, "done");
    let read = ok(dir, &["read", name]);
    read.split_once('\n').expect("a prompt first").1.to_owned()
}

#[test]
fn a_form_reaches_a_late_client_and_its_answer_reaches_the_agent_but_no_log() {
    let dir = temp_dir("acp-question");
    let _server = Server::start(&dir);
    start(&dir, "q", &["--questions", "--policy", "allow"], &[]);
    ok(&dir, &["send", "q", "ask"]);
    blocked(&dir, "q");
    let state =
        json!({"state": "blocked", "note": "Which one?", "from": "reported", "kind": "question"});
    assert_eq!(reported(&dir, "q"), state);
    let form = open(&dir, "q").remove(0);
    let events = events_until(&dir, "q", |e| e["event"] == "question");
    let event: Value = serde_json::from_str(events.last().expect("a question")).expect("JSON");
    for key in ["id", "message", "tool_call", "fields"] {
        assert_eq!(event[key], form[key], "{key}");
    }
    let kinds: Vec<_> = (form["fields"].as_array().expect("fields").iter())
        .map(|f| json!([f["id"], f["kind"], f.get("required").is_some()]))
        .collect();
    assert_eq!(
        kinds,
        [
            json!(["color", "choice", true]),
            json!(["tags", "choices", false]),
            json!(["note", "text", false]),
            json!(["count", "integer", false]),
        ]
    );
    let shown = ok(&dir, &["answer", "q"]);
    assert!(
        shown.starts_with("q1: Which one?\nPick.\ncolor (choice, required) Color\n  blue - BLUE\n"),
        "{shown}"
    );

    refused(&dir, &["answer", "q", "tags=a"], "field color is required");
    refused(
        &dir,
        &["answer", "q", "color=pink"],
        "field color takes one of blue, red",
    );
    refused(
        &dir,
        &["answer", "q", "color=red", "count=0"],
        "field count takes at least 1",
    );
    refused(
        &dir,
        &["answer", "q", "color=red", "size=1"],
        "no field size",
    );
    refused(
        &dir,
        &["answer", "q", "--request", "q9", "--decline"],
        "no question \"q9\" is open; open: q1",
    );
    let note = format!("note={SECRET}");
    ok(
        &dir,
        &["answer", "q", "color=BLUE", "tags=a", "tags=C", &note],
    );
    assert_eq!(
        said(&dir, "q"),
        "201 accept \"blue\" [\"a\",\"c\"] 20 null\n"
    );
    assert_eq!(
        closings(&dir, "q", 1),
        [json!(["q1", "accept", ["color", "tags", "note"]])]
    );
    assert_eq!(open(&dir, "q"), Vec::<Value>::new());
    refused(
        &dir,
        &["answer", "q", "--decline"],
        "name the question; open: none",
    );
    let logged = events_until(&dir, "q", |e| e["event"] == "reply").join("\n");
    let transcript = ok(&dir, &["read", "q", "--events", "--json"]);
    let screen = ok(&dir, &["read", "q", "--events"]);
    for text in [&logged, &transcript, &screen] {
        assert!(
            text.contains("Which one?") && !text.contains(SECRET),
            "{text}"
        );
    }
    assert!(
        kept_nowhere(&dir) >= 3,
        "a transcript, its record and the state"
    );
}

fn kept_nowhere(dir: &Path) -> usize {
    let mut files = 0;
    for entry in std::fs::read_dir(dir).expect("a folder") {
        let (entry, secret) = (entry.expect("an entry"), SECRET.as_bytes());
        let of = entry.file_type().expect("a type");
        if of.is_dir() {
            files += kept_nowhere(&entry.path());
        } else if of.is_file() {
            let bytes = std::fs::read(entry.path()).unwrap_or_default();
            let kept = bytes.windows(secret.len()).any(|w| w == secret);
            assert!(!kept, "{}", entry.path().display());
            files += 1;
        }
    }
    files
}

#[test]
fn decline_cancel_and_two_open_forms_are_each_answered_by_id() {
    let dir = temp_dir("acp-question-two");
    let _server = Server::start(&dir);
    start(&dir, "t", &["--questions"], &[]);
    for (flag, action) in [("--decline", "decline"), ("--cancel", "cancel")] {
        ok(&dir, &["send", "t", "ask"]);
        blocked(&dir, "t");
        ok(&dir, &["answer", "t", flag]);
        let text = said(&dir, "t");
        assert!(
            text.ends_with(&format!("201 {action} null null null null\n")),
            "{text}"
        );
    }
    ok(&dir, &["send", "t", "ask two"]);
    eventually("both forms", || ids(&dir, "t") == ["q3", "q4"]);
    refused(
        &dir,
        &["answer", "t", "--decline"],
        "name the question; open: q3, q4",
    );
    ok(&dir, &["answer", "t", "color=red", "--request", "q4"]);
    eventually("the first form alone", || ids(&dir, "t") == ["q3"]);
    blocked(&dir, "t");
    let mut piped = Shed::new(crate::SHED);
    piped
        .arg("--dir")
        .arg(&dir)
        .args(["answer", "t", "--content", "-"]);
    let sent = piped.typed(br#"{"color": "blue"}"#).status();
    assert!(sent.expect("shed answer").success());
    let text = said(&dir, "t");
    let want = "201 accept \"blue\" null null null\n202 accept \"red\" null null null\n";
    assert!(text.ends_with(want), "{text}");
}

#[test]
fn a_form_closes_for_clients_when_its_turn_its_agent_or_its_lane_ends_it() {
    let dir = temp_dir("acp-question-closed");
    let history = dir.join("history.jsonl");
    let agent = ["--history", history.to_str().expect("utf-8")];
    let mut server = Server::start(&dir);
    start(&dir, "c", &["--questions"], &agent);
    for prompt in ["ask end", "ask back"] {
        ok(&dir, &["send", "c", prompt]);
        until(&dir, "c", "done");
    }
    let withdrawn = |n: usize| -> Vec<Value> {
        let one = |n: usize| json!([format!("q{n}"), "withdrawn", null]);
        (1..=n).map(one).collect()
    };
    assert_eq!(closings(&dir, "c", 2), withdrawn(2));
    ok(&dir, &["send", "c", "ask"]);
    blocked(&dir, "c");
    ok(&dir, &["cancel", "c"]);
    until(&dir, "c", "done");
    assert_eq!(reported(&dir, "c")["note"], "cancelled");
    assert_eq!(closings(&dir, "c", 3), withdrawn(3));
    ok(&dir, &["send", "c", "ask"]);
    blocked(&dir, "c");
    ok(&dir, &["kill", "c"]);
    assert_eq!(closings(&dir, "c", 4), withdrawn(4));
    assert_eq!(open(&dir, "c"), Vec::<Value>::new());

    let resume = ["--questions", "--resume", "sess-1"];
    start(&dir, "again", &resume, &agent);
    assert_eq!(closings(&dir, "again", 4), withdrawn(4));
    assert_eq!(open(&dir, "again"), Vec::<Value>::new());
    first_turn(&dir, "again");
    stop(&mut server);
}

#[test]
fn an_unknown_field_is_shown_as_the_agent_sent_it_and_a_url_is_refused() {
    let dir = temp_dir("acp-question-odd");
    let _server = Server::start(&dir);
    start(&dir, "o", &["--questions"], &[]);
    ok(&dir, &["send", "o", "ask odd"]);
    blocked(&dir, "o");
    let form = open(&dir, "o").remove(0);
    let fields = form["fields"].as_array().expect("fields");
    let when = fields.iter().find(|f| f["id"] == "when").expect("when");
    let sent = json!({"type": "date-range", "title": "When", "span": 7});
    assert_eq!(
        (&when["kind"], &when["schema"]),
        (&json!("date-range"), &sent)
    );
    ok(&dir, &["answer", "o", "color=red", "when=[1,2]"]);
    let text = said(&dir, "o");
    let want = "201 accept \"red\" null null [1,2]\n202 Invalid params null null null null\n";
    assert_eq!(text, want);
}

#[test]
fn a_lane_that_did_not_ask_for_questions_declares_nothing_and_never_waits() {
    let dir = temp_dir("acp-question-off");
    let _server = Server::start(&dir);
    start(&dir, "n", &[], &[]);
    ok(&dir, &["send", "n", "ask"]);
    assert_eq!(said(&dir, "n"), "no forms\n");
    ok(&dir, &["send", "n", "ask anyway"]);
    let text = said(&dir, "n");
    assert!(
        text.ends_with("201 Method not found null null null null\n"),
        "{text}"
    );
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "n"])).expect("JSON");
    let session = info["session"].as_object().expect("a session");
    assert!(!session.contains_key("takes_questions") && !session.contains_key("questions"));
    let client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let answer = client.answer(&AnswerParams {
        name: "n".into(),
        request: None,
        action: AnswerAction::Decline,
        content: serde_json::Map::new(),
    });
    let err = answer.expect_err("nothing is open").to_string();
    assert!(err.contains("open: none"), "{err}");
    refused(&dir, &["run", "--questions", "--", "true"], "--acp");
}

fn kept(dir: &Path, event: &str) -> usize {
    let transcript = dir.join("sessions").join("sess-1.jsonl");
    let kept = std::fs::read_to_string(transcript).unwrap_or_default();
    let head = format!("{{\"event\":\"{event}\"");
    kept.lines().filter(|l| l.starts_with(&head)).count()
}

fn forms(dir: &Path, name: &str, last: &str) -> Vec<Value> {
    let lines = events_until(dir, name, |e| e["event"] == last);
    let events = lines
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).expect("JSON"));
    let form = |e: &Value| {
        e["event"]
            .as_str()
            .is_some_and(|k| k.starts_with("question"))
    };
    let events = events.filter(form);
    events
        .map(|e| json!([e["event"], e["id"], e.get("outcome")]))
        .collect()
}

#[test]
fn a_form_opened_while_serve_was_down_is_listed_and_takes_its_answer() {
    let dir = temp_dir("acp-question-open");
    let file = dir.join("shown");
    let mut server = Server::start(&dir);
    start(&dir, "w", &["--questions"], &[]);
    ok(
        &dir,
        &["send", "w", &format!("ask while {}", file.display())],
    );
    until(&dir, "w", "working");
    stop(&mut server);
    std::fs::write(&file, "").expect("the file");
    eventually("the form", || kept(&dir, "question") == 1);
    let _again = Server::start(&dir);
    assert_eq!(ids(&dir, "w"), ["q1"]);
    blocked(&dir, "w");
    let asked = json!(["question", "q1", null]);
    assert_eq!(forms(&dir, "w", "question"), std::slice::from_ref(&asked));
    refused(&dir, &["answer", "w", "tags=a"], "field color is required");
    server.1.advance(std::time::Duration::from_secs(20));
    ok(&dir, &["answer", "w", "color=red"]);
    eventually("the answer", || ids(&dir, "w").is_empty());
    let closed = json!(["question_closed", "q1", "accept"]);
    assert_eq!(forms(&dir, "w", "question_closed"), [asked, closed]);
    std::fs::remove_file(&file).expect("the file goes");
    assert_eq!(said(&dir, "w"), "201 accept \"red\" null null null\n");
    ok(&dir, &["kill", "w"]);
}

#[test]
fn a_form_closed_while_serve_was_down_is_open_no_more_and_takes_no_answer() {
    let dir = temp_dir("acp-question-shut");
    let file = dir.join("shown");
    std::fs::write(&file, "").expect("the file");
    let mut server = Server::start(&dir);
    start(&dir, "w", &["--questions"], &[]);
    ok(
        &dir,
        &["send", "w", &format!("ask while {}", file.display())],
    );
    blocked(&dir, "w");
    assert_eq!(ids(&dir, "w"), ["q1"]);
    stop(&mut server);
    std::fs::remove_file(&file).expect("the file goes");
    eventually("its end", || kept(&dir, "question_closed") == 1);
    let _again = Server::start(&dir);
    assert_eq!(open(&dir, "w"), Vec::<Value>::new());
    let closed = json!(["question_closed", "q1", "withdrawn"]);
    assert_eq!(
        forms(&dir, "w", "question_closed"),
        std::slice::from_ref(&closed)
    );
    refused(&dir, &["answer", "w", "color=red"], "open: none");
    until(&dir, "w", "done");
    server.1.advance(std::time::Duration::from_secs(20));
    ok(&dir, &["send", "w", "ask"]);
    blocked(&dir, "w");
    let next = json!(["question", "q2", null]);
    assert_eq!(forms(&dir, "w", "question"), [closed, next]);
    ok(&dir, &["kill", "w"]);
}

#[test]
fn a_prompt_or_a_steered_message_sent_under_an_open_form_leaves_the_lane_blocked() {
    let dir = temp_dir("acp-question-prompt");
    let _server = Server::start(&dir);
    start(&dir, "p", &["--questions"], &["--steer"]);
    ok(&dir, &["send", "p", "ask"]);
    blocked(&dir, "p");
    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let steer = json!({"name": "p", "text": "use tabs", "steer": true});
    let _: Value = client.call(Method::Send, &steer).expect("a steered send");
    ok(&dir, &["send", "p", "more"]);
    let events = events_until(&dir, "p", |e| e["event"] == "turn" && e["prompt"] == "more");
    let states: Vec<Value> = (events.iter())
        .map(|l| serde_json::from_str::<Value>(l).expect("JSON"))
        .filter(|e| e["event"] == "state")
        .map(|e| e["state"].clone())
        .collect();
    assert_eq!(states, ["working", "blocked"]);
    blocked(&dir, "p");
    assert_eq!(ids(&dir, "p"), ["q1"]);
    ok(&dir, &["kill", "p"]);
}

fn record(dir: &Path) {
    let providers = Paths::in_dir(dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    let record = "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\nstatus = \"echo in\"\n\
                  effort_args = [\"--effort\", \"{effort}\"]\nefforts = [\"low\", \"high\"]\n\
                  session_files = [\"projects/*/{session}.jsonl\"]\n";
    std::fs::write(providers.join("fake.toml"), record).expect("write the record");
}

fn restart(dir: &Path, name: &str) {
    let mut conn = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let to = Setting {
        effort: Some("high".to_owned()),
        policy: None,
    };
    let name = name.to_owned();
    let params = SetParams {
        name,
        to,
        confirm: true,
    };
    let applied: Applied = conn.call(Method::Set, &params).expect("acp.set");
    assert_eq!(applied, Applied::Restarted);
}

fn opened(dir: &Path, name: &str, times: usize) {
    let seen = std::cell::Cell::new(0);
    events_until(dir, name, |e| {
        seen.set(seen.get() + usize::from(e["event"] == "phase" && e["phase"] == "ready"));
        seen.get() == times
    });
}

#[test]
fn a_restart_or_a_move_to_another_account_ends_blocked_with_the_form_also_when_the_move_fails() {
    let dir = temp_dir("acp-question-move");
    record(&dir);
    let _server = Server::start(&dir);
    for name in ["a", "b", "c"] {
        ok(&dir, &["account", "add", "fake", name]);
        ok(&dir, &["account", "status", "fake", name]);
    }
    ok(&dir, &["account", "use", "fake", "a"]);
    let history = dir.join("m.jsonl");
    let agent = ["--history", history.to_str().expect("utf-8")];
    start(&dir, "m", &["--questions", "--account", "auto"], &agent);
    ok(&dir, &["send", "m", "account keep"]);
    until(&dir, "m", "done");
    let after = |state: &str, starts: usize| {
        opened(&dir, "m", starts);
        until(&dir, "m", state);
        assert_eq!(open(&dir, "m"), Vec::<Value>::new());
        reported(&dir, "m")["note"].clone()
    };

    ok(&dir, &["send", "m", "ask later"]);
    blocked(&dir, "m");
    restart(&dir, "m");
    assert_eq!(after("done", 2), "end_turn");

    ok(&dir, &["send", "m", "ask later"]);
    blocked(&dir, "m");
    ok(&dir, &["account", "use", "fake", "b"]);
    assert_eq!(after("done", 3), "end_turn");

    let sessions = dir.join("accounts/fake/c/projects");
    std::fs::write(&sessions, "").expect("a file where the sessions' folder goes");
    ok(&dir, &["send", "m", "ask"]);
    blocked(&dir, "m");
    ok(&dir, &["account", "use", "fake", "c"]);
    let why = after("error", 4);
    let why = why.as_str().expect("a note");
    assert!(why.starts_with("moving the session to c: "), "{why}");
    let on = |name: &str| {
        let info: Value = serde_json::from_str(&ok(&dir, &["get", "m"])).expect("JSON");
        assert_eq!(info["account"], name);
    };
    on("b");

    std::fs::remove_file(&sessions).expect("the file goes");
    ok(&dir, &["send", "m", "ask"]);
    blocked(&dir, "m");
    ok(&dir, &["account", "use", "fake", "c"]);
    assert_eq!(after("done", 5), "end_turn");
    on("c");
    let read = ok(&dir, &["read", "m"]);
    let moved = read
        .matches("you said: The owner moved this session")
        .count();
    assert_eq!(moved, 1, "{read}");
    let ends: Vec<Value> = (1..=4)
        .map(|n| json!([format!("q{n}"), "withdrawn", null]))
        .collect();
    assert_eq!(closings(&dir, "m", 4), ends);
    ok(&dir, &["kill", "m"]);
}
