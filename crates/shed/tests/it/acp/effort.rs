use std::io::BufRead as _;
use std::path::Path;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_host::Paths;
use shed_host::proto::{Applied, Method, SetParams, Setting, Target, TerminalInfo};

use super::{asleep, events_until, first_turn, is_state, ok, ready, sleepy_server, until};
use crate::agent::FAKE;
use crate::common::{Server, eventually, temp_dir};

fn record(dir: &Path) {
    let providers = Paths::in_dir(dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    let record = "id = \"fake\"\neffort_args = [\"--effort\", \"{effort}\"]\n\
                  efforts = [\"low\", \"medium\", \"high\", \"max\"]\n";
    std::fs::write(providers.join("fake.toml"), record).expect("write the record");
}

fn start(dir: &Path, name: &str, run: &[&str], agent: &[&str]) {
    let label = format!("run={name}");
    let head = [
        "run", "--name", name, "--label", &label, "--acp", "fake", "--model", "smart",
    ];
    ok(dir, &[&head[..], run, &["--", FAKE], agent].concat());
    ready(dir, name);
}

fn shown(dir: &Path, name: &str) -> [Value; 2] {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    let all: Value = serde_json::from_str(&ok(dir, &["ls", "--json"])).expect("JSON");
    let rows = all.as_array().expect("a list");
    let row = rows.iter().find(|t| t["name"] == name).expect("a row");
    [&info, row].map(|t| json!([t["session"]["effort"], t["session"]["effort_live"]]))
}

fn both(effort: &Value, live: &Value) -> [Value; 2] {
    let one = json!([effort, live]);
    [one.clone(), one]
}

fn shows(dir: &Path, name: &str, effort: &str) {
    eventually(&format!("{name} at {effort}"), || {
        shown(dir, name) == both(&json!(effort), &json!(true))
    });
}

fn turn(dir: &Path, name: &str, prompt: &str) -> String {
    ok(dir, &["send", name, prompt]);
    until(dir, name, "done");
    let said = ok(dir, &["read", name, "--lines", "1"]);
    said.trim_end().to_owned()
}

fn set(dir: &Path, name: &str, effort: &str) {
    let mut conn = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let to = Setting {
        effort: Some(effort.to_owned()),
        policy: None,
    };
    let params = SetParams {
        name: name.to_owned(),
        to,
        confirm: false,
    };
    let applied: Applied = conn.call(Method::Set, &params).expect("acp.set");
    assert_eq!(applied, Applied::Live);
}

fn attached(dir: &Path, name: &str, last: &str) -> String {
    let mut conn = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let target = Target {
        name: name.to_owned(),
    };
    let _: TerminalInfo = conn.call(Method::Attach, &target).expect("attach");
    let (mut screen, _writer) = conn.split();
    let patience = Some(shed_host::clock::PATIENCE);
    let line = screen.get_ref();
    line.set_read_timeout(patience).expect("a timeout");
    let mut seen = String::new();
    while !seen.contains(last) {
        let got = screen.fill_buf().expect("the screen");
        assert!(!got.is_empty(), "no {last:?}: {seen:?}");
        seen.push_str(&String::from_utf8_lossy(got));
        let read = got.len();
        screen.consume(read);
    }
    seen
}

fn efforts(dir: &Path, name: &str) -> Vec<Value> {
    let events = events_until(dir, name, is_state("done"));
    let events = events
        .iter()
        .map(|l| serde_json::from_str(l).expect("JSON"));
    let mut told: Vec<Value> = events
        .filter(|e: &Value| e["event"] == "session")
        .map(|e| e["effort"].clone())
        .collect();
    told.dedup();
    told
}

#[test]
fn bug_931_an_effort_in_the_arguments_is_the_one_the_session_runs_at_and_shows_until_it_changes() {
    let dir = temp_dir("acp-effort");
    record(&dir);
    let _server = Server::start(&dir);
    for from in ["default", "medium"] {
        start(&dir, from, &["--effort", "high"], &["--effort-from", from]);
        shows(&dir, from, "high");
        assert_eq!(turn(&dir, from, "effort"), "effort high");
        assert_eq!(efforts(&dir, from), [json!("high")]);
        assert!(turn(&dir, from, "args").ends_with(" --effort high"));
        assert_eq!(turn(&dir, from, "effort high"), "effort high");
        assert_eq!(shown(&dir, from), both(&json!("high"), &json!(true)));
        set(&dir, from, "low");
        shows(&dir, from, "low");
        assert_eq!(turn(&dir, from, "effort"), "effort low");
        assert_eq!(turn(&dir, from, "effort medium"), "effort medium");
        shows(&dir, from, "medium");
    }
}

#[test]
fn a_lane_with_no_effort_shows_what_the_agent_reads_and_one_the_agent_does_not_list_is_said() {
    let dir = temp_dir("acp-effort-none");
    record(&dir);
    let _server = Server::start(&dir);
    start(&dir, "none", &[], &["--effort-from", "default"]);
    shows(&dir, "none", "default");
    start(&dir, "cannot", &[], &[]);
    first_turn(&dir, "cannot");
    assert_eq!(shown(&dir, "cannot"), both(&Value::Null, &Value::Null));
    start(&dir, "args", &["--effort", "high"], &[]);
    first_turn(&dir, "args");
    assert_eq!(shown(&dir, "args"), both(&json!("high"), &Value::Null));
    let read = ok(&dir, &["read", "args"]);
    assert!(!read.contains("effort"), "{read}");
    let unlisted = ["--effort-from", "medium"];
    start(&dir, "unlisted", &["--effort", "max"], &unlisted);
    shows(&dir, "unlisted", "medium");
    let why = "shed: the session goes on without its effort pick: the agent lists no effort max; \
               it lists default, low, medium, high";
    ok(
        &dir,
        &["wait", "unlisted", "--output", why, "--timeout", "60"],
    );
}

#[test]
fn a_session_loaded_again_runs_at_the_effort_it_had() {
    let dir = temp_dir("acp-effort-again");
    record(&dir);
    let server = sleepy_server(&dir);
    let history = dir.join("a.jsonl");
    let history = history.to_str().expect("utf-8");
    let agent = ["--effort-from", "default", "--history", history];
    start(&dir, "a", &["--effort", "high"], &agent);
    first_turn(&dir, "a");
    for (change, now) in [("", "high"), ("set", "low"), ("agent", "medium")] {
        match change {
            "set" => set(&dir, "a", now),
            "agent" => assert_eq!(turn(&dir, "a", "effort medium"), "effort medium"),
            _ => {}
        }
        shows(&dir, "a", now);
        asleep(&server.1, &dir, "a");
        assert_eq!(turn(&dir, "a", "effort"), format!("effort {now}"));
        assert_eq!(shown(&dir, "a"), both(&json!(now), &json!(true)));
    }
    ok(&dir, &["kill", "a"]);
    let resume = ["--resume", "sess-1", "--effort", "high"];
    start(&dir, "b", &resume, &agent);
    shows(&dir, "b", "high");
    assert_eq!(turn(&dir, "b", "effort"), "effort high");
}

#[test]
fn a_refused_effort_is_said_once_and_not_tried_again_when_the_session_is_loaded() {
    let dir = temp_dir("acp-effort-refused");
    record(&dir);
    let server = sleepy_server(&dir);
    let history = dir.join("a.jsonl");
    let history = history.to_str().expect("utf-8");
    let agent = ["--effort-from", "medium", "--history", history];
    start(&dir, "a", &["--effort", "max"], &agent);
    first_turn(&dir, "a");
    asleep(&server.1, &dir, "a");
    assert_eq!(turn(&dir, "a", "effort"), "effort medium");
    assert_eq!(shown(&dir, "a"), both(&json!("medium"), &json!(true)));
    let screen = attached(&dir, "a", "effort medium");
    let said = screen.matches("without its effort pick").count();
    assert_eq!(said, 1, "{screen}");
}
