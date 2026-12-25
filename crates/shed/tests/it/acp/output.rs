use std::path::Path;

use serde_json::{Value, json};

use super::{events_until, ok, ready};
use crate::agent::FAKE;
use crate::common::{Server, temp_dir};

const LIMIT: usize = 8 * 1024;

fn update(id: &str, status: &str, more: Value) -> Value {
    let mut update = json!({"sessionUpdate": "tool_call_update", "toolCallId": id});
    if !status.is_empty() {
        update["status"] = status.into();
    }
    let Value::Object(more) = more else {
        panic!("fields: {more}")
    };
    for (key, value) in more {
        update[key] = value;
    }
    update
}

fn start(id: &str, kind: &str) -> Value {
    json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": id, "kind": kind, "status": "in_progress"})
}

fn content(text: &str) -> Value {
    json!({"content": [{"type": "content", "content": {"type": "text", "text": text}}]})
}

fn meta(key: &str, data: &str) -> Value {
    json!({"_meta": {key: {"terminal_id": "t", "data": data}}})
}

fn exit(code: i32) -> Value {
    json!({"_meta": {"terminal_exit": {"terminal_id": "t", "exit_code": code, "signal": null}}})
}

fn calls(dir: &Path, agent: &str, updates: &[Value]) -> Vec<Value> {
    let file = dir.join(format!("{agent}.jsonl"));
    let lines: Vec<_> = updates.iter().map(Value::to_string).collect();
    std::fs::write(&file, lines.join("\n")).expect("write the updates");
    let label = format!("run={agent}");
    let run = [
        "run", "--name", agent, "--label", &label, "--acp", agent, "--",
    ];
    let file = file.to_str().expect("utf-8");
    ok(dir, &[&run[..], &[FAKE, "--replay", file]].concat());
    ready(dir, agent);
    ok(dir, &["send", agent, "replay"]);
    let events = events_until(dir, agent, |e| e["event"] == "reply");
    let events = events
        .iter()
        .map(|l| serde_json::from_str(l).expect("JSON"));
    events
        .filter(|e: &Value| e["event"] == "tool_call")
        .collect()
}

type Row = (String, String, Value, Value);

fn row(id: &str, status: &str, code: Option<i32>, output: Option<Value>) -> Row {
    let none = || json!("none");
    (
        id.to_owned(),
        status.to_owned(),
        code.map_or_else(none, Value::from),
        output.unwrap_or_else(none),
    )
}

fn said(text: &str) -> Value {
    json!({"text": text})
}

fn ended(calls: &[Value]) -> Vec<Row> {
    let ended = calls.iter().filter(|c| c["status"] != "in_progress");
    let field = |c: &Value, key: &str| c.get(key).cloned().unwrap_or_else(|| "none".into());
    let name = |c: &Value, key: &str| c[key].as_str().unwrap_or_default().to_owned();
    let row = |c: &Value| {
        let (id, status) = (name(c, "id"), name(c, "status"));
        (id, status, field(c, "exit_code"), field(c, "output"))
    };
    ended.map(row).collect()
}

#[test]
fn an_agent_with_no_record_gives_a_command_s_output_as_the_content_of_its_last_update() {
    let dir = temp_dir("out-plain");
    let _server = Server::start(&dir);
    let calls = calls(
        &dir,
        "fake",
        &[
            start("ok", "execute"),
            update("ok", "", content("a description")),
            update("ok", "completed", content("12 passed\n")),
            start("bad", "execute"),
            update("bad", "failed", content("```\nExit code 2\n```")),
            start("quiet", "execute"),
            update("quiet", "completed", json!({"rawOutput": {"exit_code": 0}})),
            start("empty", "execute"),
            update("empty", "completed", content("\n")),
            start("read", "read"),
            update("read", "completed", content("fn main() {}")),
        ],
    );
    assert_eq!(
        ended(&calls),
        [
            row("ok", "pending", None, None),
            row("ok", "completed", None, Some(said("12 passed"))),
            row("bad", "failed", None, Some(said("```\nExit code 2\n```"))),
            row("quiet", "completed", Some(0), None),
            row("empty", "completed", None, None),
            row("read", "completed", None, None),
        ]
    );
    let read = ok(&dir, &["read", "fake", "--events", "--json"]);
    assert!(read.contains("\"tool_call\"") && !read.contains("12 passed"));
    let sessions = std::fs::read_dir(dir.join("sessions")).expect("the sessions");
    for file in sessions {
        let kept = std::fs::read_to_string(file.expect("an entry").path()).unwrap_or_default();
        assert!(!kept.contains("12 passed"), "not on disk: {kept}");
    }
}

#[test]
fn claude_s_fence_and_exit_line_are_not_output_and_a_declared_terminal_reads_the_same() {
    let dir = temp_dir("out-claude");
    let _server = Server::start(&dir);
    let calls = calls(
        &dir,
        "claude-acp",
        &[
            start("ok", "execute"),
            update("ok", "completed", content("```console\nreplay\n```")),
            start("fence", "execute"),
            update(
                "fence",
                "completed",
                content("````console\n```\na\n```\n````"),
            ),
            start("bad", "execute"),
            update("bad", "failed", content("```\nExit code 2\nboom\n```")),
            start("false", "execute"),
            update("false", "failed", content("```\nExit code 1\n```")),
            start("says", "execute"),
            update("says", "completed", content("```console\nExit code 3\n```")),
            start("whole", "execute"),
            update("whole", "", meta("terminal_output", "part")),
            update("whole", "", meta("terminal_output", "Exit code 2\nboom\n")),
            update("whole", "failed", exit(2)),
        ],
    );
    assert_eq!(
        ended(&calls),
        [
            row("ok", "completed", None, Some(said("replay"))),
            row("fence", "completed", None, Some(said("```\na\n```"))),
            row("bad", "failed", Some(2), Some(said("boom"))),
            row("false", "failed", Some(1), None),
            row("says", "completed", None, Some(said("Exit code 3"))),
            row("whole", "failed", Some(2), Some(said("boom"))),
        ]
    );
}

#[test]
fn codex_s_pieces_add_up_to_the_end_of_the_output_and_are_no_events_of_their_own() {
    let dir = temp_dir("out-codex");
    let _server = Server::start(&dir);
    let mut last = meta("terminal_output_delta", "replay\n");
    last["_meta"]["terminal_exit"] = exit(0)["_meta"]["terminal_exit"].clone();
    let mut updates = vec![
        start("once", "execute"),
        update("once", "completed", last),
        start("declared", "execute"),
        update("declared", "", meta("terminal_output", "one\n")),
        start("flood", "execute"),
    ];
    let line = format!("{}\n", "ก".repeat(1365));
    let flood = update("flood", "", meta("terminal_output_delta", &line));
    updates.extend(std::iter::repeat_n(flood, 1_000));
    updates.extend([
        update("declared", "", meta("terminal_output", "two\n")),
        update("declared", "failed", exit(101)),
        update(
            "flood",
            "",
            meta("terminal_output_delta", "error: the end\n"),
        ),
        update("flood", "failed", exit(1)),
        start("quiet", "execute"),
        update("quiet", "completed", exit(0)),
    ]);
    let calls = calls(&dir, "codex-acp", &updates);
    assert_eq!(calls.len(), 8, "a start and an end each");
    let mut rows = ended(&calls);
    let (_, status, code, output) = rows.remove(2);
    let text = output["text"].as_str().expect("the end");
    assert_eq!((status.as_str(), code), ("failed", json!(1)));
    assert!(text.ends_with("ก\nerror: the end") && text.starts_with('ก'));
    assert!(text.len() <= LIMIT && text.len() > LIMIT - 3);
    let printed = 1_000 * line.len() + "error: the end".len();
    assert_eq!(output["cut"], json!(printed - text.len()));
    assert_eq!(
        rows,
        [
            row("once", "completed", Some(0), Some(said("replay"))),
            row("declared", "failed", Some(101), Some(said("one\ntwo"))),
            row("quiet", "completed", Some(0), None),
        ]
    );
}
