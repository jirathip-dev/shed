use std::path::Path;

use serde_json::{Value, json};
use shed_host::Paths;

use super::{asleep, events_until, is_state, ok, ready, start_fake, start_with_history, until};
use crate::common::{Server, temp_dir};

const RECORD: &str = "id = \"fake\"\n[model_used]\nupdate = \"agent_message_chunk\"\n\
                      path = [\"fake\", \"wrote\", \"model\"]\nsubagent = [\"fake\", \"parent\"]\n\
                      ignore = [\"fake-itself\"]\n";

fn record(dir: &Path, text: &str) {
    let providers = Paths::in_dir(dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    std::fs::write(providers.join("fake.toml"), text).expect("write the record");
}

fn turn(dir: &Path, name: &str, prompt: &str) -> Value {
    ok(dir, &["send", name, prompt]);
    until(dir, name, "done");
    used(dir, name)
}

fn used(dir: &Path, name: &str) -> Value {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    assert_eq!(info["session"]["model"], "fast", "the picked model stays");
    let used = info["session"].get("model_used");
    assert_ne!(used, Some(&Value::Null), "absent, not null");
    used.cloned().unwrap_or_default()
}

fn shown(dir: &Path, name: &str) -> Vec<Value> {
    ok(dir, &["state", name, "error", "--note", "read to here"]);
    let events = events_until(dir, name, is_state("error"));
    let events = events.iter().map(|l| serde_json::from_str::<Value>(l));
    let events = events.map(|e| e.expect("JSON"));
    let sessions = events.filter(|e| e["event"] == "session");
    sessions.map(|e| e["model_used"].clone()).collect()
}

#[test]
fn each_model_that_answers_is_shown_in_turn_and_nothing_else_changes_it() {
    let dir = temp_dir("acp-model-used");
    let _server = Server::start(&dir);
    record(&dir, RECORD);
    start_fake(&dir, "m", "fake");
    assert_eq!(used(&dir, "m"), Value::Null, "no reply yet");
    assert_eq!(turn(&dir, "m", "hi"), Value::Null, "a reply that says none");
    for (prompt, model) in [
        ("by alpha-1", "alpha-1"),
        ("by alpha-1", "alpha-1"),
        ("by beta-2", "beta-2"),
        ("by gamma-3 subagent", "beta-2"),
        ("by gamma-3 child", "beta-2"),
        ("by fake-itself", "beta-2"),
        ("by ", "beta-2"),
        ("hi", "beta-2"),
        ("by alpha-1", "alpha-1"),
    ] {
        assert_eq!(turn(&dir, "m", prompt), model, "{prompt}");
    }
    let mut changes = shown(&dir, "m");
    changes.dedup();
    let want = json!([null, "alpha-1", "beta-2", "alpha-1"]);
    assert_eq!(Value::from(changes), want);
}

#[test]
fn an_agent_whose_record_says_nothing_of_it_has_no_model_used() {
    let dir = temp_dir("acp-model-used-none");
    let _server = Server::start(&dir);
    record(&dir, "id = \"fake\"\n");
    start_fake(&dir, "m", "fake");
    assert_eq!(turn(&dir, "m", "by alpha-1"), Value::Null);
    assert!(shown(&dir, "m").iter().all(Value::is_null));
}

#[test]
fn a_wake_keeps_it_and_a_resumed_session_shows_it_from_its_next_reply() {
    let dir = temp_dir("acp-model-used-resume");
    let history = dir.join("history.jsonl");
    let server = Server::with_env(&dir, "3600", &[("SHED_ACP_HIBERNATE_AFTER", "20")]);
    record(&dir, RECORD);
    start_with_history(&dir, "m", &history, &[]);
    ready(&dir, "m");
    assert_eq!(turn(&dir, "m", "by alpha-1"), "alpha-1");
    assert_eq!(turn(&dir, "m", "by beta-2"), "beta-2");
    asleep(&server.1, &dir, "m");
    assert_eq!(used(&dir, "m"), "beta-2");
    assert_eq!(turn(&dir, "m", "hi"), "beta-2", "awake again");
    assert_eq!(turn(&dir, "m", "by alpha-1"), "alpha-1");
    let mut changes = shown(&dir, "m");
    changes.dedup();
    assert_eq!(
        Value::from(changes),
        json!([null, "alpha-1", "beta-2", "alpha-1"]),
        "the replayed history is no reply"
    );
    ok(&dir, &["kill", "m"]);
    start_with_history(&dir, "r", &history, &["--resume", "sess-1"]);
    ready(&dir, "r");
    assert_eq!(used(&dir, "r"), Value::Null);
    assert_eq!(turn(&dir, "r", "by beta-2"), "beta-2");
}
