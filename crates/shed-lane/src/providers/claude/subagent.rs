use serde_json::{Value, json};

use super::Claude;
use super::tests::{record, show};
use crate::drivers::stream::Wire as _;
use crate::Heard;

#[test]
fn a_subagents_lines_are_heard_under_its_call_and_leave_the_turn_alone() {
    let provider = record();
    let mut wire = Claude::default();
    let usage = |n: u64| json!({"input_tokens": n, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0});
    let call = |id: &str, name: &str, input: Value| json!({"type": "tool_use", "id": id, "name": name, "input": input});
    let delta = json!({"type": "content_block_delta", "delta": {"type": "text_delta", "text": "inner"}});
    let todos = json!([{"content": "a", "status": "pending"}]);
    let result = |sub: Value| json!({"type": "result", "parent_tool_use_id": sub, "stop_reason": "end_turn",
        "usage": {"output_tokens": 1}, "modelUsage": {"m": {"contextWindow": 1000}}});
    let lines = [
        json!({"type": "system", "subtype": "init", "model": "top-model", "parent_tool_use_id": null}),
        json!({"type": "assistant", "parent_tool_use_id": null,
            "message": {"model": "top-model-1", "usage": usage(100), "content": [call("t1", "Task", json!({"prompt": "look"}))]}}),
        json!({"type": "system", "subtype": "init", "model": "sub-model", "parent_tool_use_id": "t1"}),
        json!({"type": "user", "isReplay": true, "parent_tool_use_id": "t1"}),
        json!({"type": "stream_event", "parent_tool_use_id": "t1", "event": delta}),
        json!({"type": "assistant", "parent_tool_use_id": "t1", "message": {"model": "sub-model-1", "usage": usage(9000),
            "content": [call("s1", "Bash", json!({"command": "ls"})), call("s2", "TodoWrite", json!({"todos": todos}))]}}),
        json!({"type": "user", "parent_tool_use_id": "t1",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "s1"}]}}),
        result(json!("t1")),
        json!({"type": "user", "parent_tool_use_id": null,
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t1"}]}}),
        json!({"type": "stream_event", "parent_tool_use_id": null, "event": delta}),
        result(Value::Null),
    ];
    let seen: Vec<String> = lines
        .iter()
        .flat_map(|line| wire.heard(line, &provider))
        .map(|heard| match &heard {
            Heard::Text { parent, .. } => format!("text {parent:?}"),
            Heard::Plan { parent, .. } => format!("plan {parent:?}"),
            Heard::Tool(t) => format!("tool {} {:?} {:?}", t.id, t.status, t.parent),
            heard => show(heard, &provider),
        })
        .collect();
    let want = [
        "ready",
        "session Some(\"top-model\") 4 None",
        "session None 0 None",
        "answered top-model-1",
        "tool t1 Some(\"in_progress\") None",
        "text Some(\"t1\")",
        "tool s1 Some(\"in_progress\") Some(\"t1\")",
        "tool s2 Some(\"in_progress\") Some(\"t1\")",
        "plan Some(\"t1\")",
        "tool s1 Some(\"completed\") Some(\"t1\")",
        "tool t1 Some(\"completed\") None",
        "text None",
        "usage {\"used\":100,\"size\":1000}",
        "end end_turn None Some(Tokens { input: 0, cache_read: 0, cache_write: 0, output: 1 })",
    ];
    assert_eq!(seen, want);
}
