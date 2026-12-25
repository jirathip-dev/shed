use std::path::Path;

use serde_json::{Value, json};
use shed_proto::{Provider, Tokens};

use super::Claude;
use crate::drivers::stream::Wire as _;
use crate::Heard;

pub(super) fn record() -> Provider {
    let catalog = shed_host::providers::Catalog::load(Path::new("/no-such-dir")).0;
    catalog.by_id("claude-acp").cloned().unwrap_or_default()
}

pub(super) fn show(heard: &Heard, provider: &Provider) -> String {
    match heard {
        Heard::Session { model, models, commands } => format!(
            "session {model:?} {} {:?}",
            models.as_ref().map_or(0, Vec::len),
            commands.as_ref().and_then(|c| c.iter().find(|c| c[0] == "compact"))
        ),
        Heard::Answered(model) => format!("answered {model}"),
        Heard::Ready => "ready".to_owned(),
        Heard::Prompted => "prompted".to_owned(),
        Heard::Text { .. } => "text".to_owned(),
        Heard::Tool(t) => format!(
            "tool {} {:?} {:?} {:?} {:?} {} {:?}",
            t.id, t.title, t.kind, t.status, t.locations, t.raw_input.is_some(), t.exit_code
        ),
        Heard::Plan { entries, .. } => format!("plan {entries:?}"),
        Heard::Mode(m) => format!("mode {m}"),
        Heard::Modes { mode, modes } => format!("modes {mode} {}", modes.len()),
        Heard::Effort(e) => format!("effort {e}"),
        Heard::Usage(u) => format!("usage {}", serde_json::to_string(u).unwrap_or_default()),
        Heard::Limit(at) => format!("limit {at:?}"),
        Heard::Quota(u) => format!("quota {:?} {:?}", u.windows, u.extra),
        Heard::TurnEnd { stop, error, tokens, meta } => {
            let error = error.as_ref().map(|e| e.why.as_str());
            let tokens = tokens.or_else(|| meta.as_ref().and_then(|m| provider.tokens(m)));
            format!("end {stop} {error:?} {tokens:?}")
        }
        Heard::Ask(_)
        | Heard::Question(_)
        | Heard::Withdrawn(_)
        | Heard::Steered(..)
        | Heard::Skipped(_)
        | Heard::Note(_) => "other".to_owned(),
    }
}

#[test]
fn a_recorded_session_reads_as_shed_hears_it() {
    let provider = record();
    let fixture = include_str!("../../../tests/fixtures/claude-stream.jsonl");
    let mut wire = Claude::default();
    let (mut text, mut seen) = (String::new(), Vec::new());
    let mut result = String::new();
    for line in fixture.lines() {
        let line: Value = serde_json::from_str(line).unwrap_or_default();
        if line["type"] == "result" {
            result = line["result"].as_str().unwrap_or_default().to_owned();
        }
        for heard in wire.heard(&line, &provider) {
            match heard {
                Heard::Text { text: chunk, .. } => text.push_str(&chunk),
                heard => seen.push(show(&heard, &provider)),
            }
        }
    }
    let p = "/home/user/project/missing.txt";
    let by = || "answered claude-haiku-5-5".to_owned();
    let want = [
        "ready".to_owned(),
        "session Some(\"claude-haiku-5-5\") 4 None".to_owned(),
        "session None 0 Some([\"compact\", \"\", \"\"])".to_owned(),
        "mode bypassPermissions".to_owned(),
        "prompted".to_owned(),
        by(),
        "tool toolu_011S7X43YDhFun28C7kdu5EV Some(\"Bash\") Some(\"execute\") Some(\"pending\") [] false None".to_owned(),
        by(),
        "tool toolu_011S7X43YDhFun28C7kdu5EV Some(\"echo hi\") Some(\"execute\") Some(\"in_progress\") [] true None".to_owned(),
        "tool toolu_01VYNFgj92R5N4E6eHmMYytH Some(\"Read\") Some(\"read\") Some(\"pending\") [] false None".to_owned(),
        "tool toolu_011S7X43YDhFun28C7kdu5EV None None Some(\"completed\") [] false Some(0)".to_owned(),
        by(),
        format!("tool toolu_01VYNFgj92R5N4E6eHmMYytH Some({p:?}) Some(\"read\") Some(\"in_progress\") [{p:?}] true None"),
        "tool toolu_01LeE8tGhGih4S9HBqXyVqPi Some(\"ToolSearch\") None Some(\"pending\") [] false None".to_owned(),
        "tool toolu_01VYNFgj92R5N4E6eHmMYytH None None Some(\"failed\") [] false None".to_owned(),
        by(),
        "tool toolu_01LeE8tGhGih4S9HBqXyVqPi Some(\"ToolSearch\") None Some(\"in_progress\") [] true None".to_owned(),
        "tool toolu_01LeE8tGhGih4S9HBqXyVqPi None None Some(\"completed\") [] false None".to_owned(),
        "quota [Window { id: \"7d\", used_pct: 30, resets_at: Some(1795150800) }] Some(false)".to_owned(),
        by(),
        by(),
        "usage {\"used\":19165,\"size\":1000000,\"cost\":{\"amount\":0.00217633,\"currency\":\"USD\"}}".to_owned(),
        format!("end end_turn None {:?}", Some(Tokens { input: 4, cache_read: 29983, cache_write: 7768, output: 645 })),
    ];
    assert_eq!(seen, want);
    assert!(!result.is_empty());
    assert_eq!(text, result);
}

#[test]
fn a_rejected_limit_an_error_and_a_plan_are_heard() {
    let mut wire = Claude::default();
    let mut hear = |line: Value| -> Vec<String> {
        let provider = record();
        wire.heard(&line, &provider).iter().map(|h| show(h, &provider)).collect()
    };
    let info = json!({"status": "rejected", "resetsAt": 1_795_150_800, "rateLimitType": "five_hour"});
    let limit = json!({"type": "rate_limit_event", "rate_limit_info": info});
    assert_eq!(hear(limit), ["limit Some(\"1795150800\")"]);
    let error = json!({"type": "result", "subtype": "success", "is_error": true,
        "result": "Failed to authenticate. API Error: 401", "stop_reason": null});
    assert_eq!(hear(error), ["end end_turn Some(\"Failed to authenticate. API Error: 401\") Some(Tokens { input: 0, cache_read: 0, cache_write: 0, output: 0 })"]);
    let todos = json!([{"content": "a", "status": "pending"}]);
    let call = json!({"type": "tool_use", "id": "t1", "name": "TodoWrite", "input": {"todos": todos}});
    let plan = json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [call]}});
    let failed = json!({"type": "tool_result", "tool_use_id": "t2", "content": "Exit code 2\nboom", "is_error": true});
    let failed = json!({"type": "user", "message": {"content": [failed]}, "tool_use_result": "Error: Exit code 2\nboom"});
    assert_eq!(hear(failed).first().map(String::as_str), Some("tool t2 None None Some(\"failed\") [] false Some(2)"));
    let heard = hear(plan);
    assert_eq!(heard.get(1).map(String::as_str), Some("plan [Object {\"content\": String(\"a\"), \"status\": String(\"pending\")}]"));
    let dual = json!({"type": "rate_limit_event", "rate_limit_info": {
        "status": "allowed",
        "isUsingOverage": false,
        "unifiedWindows": {
            "five_hour": {"utilization": 0.22, "resetsAt": 1_795_100_000, "status": "allowed"},
            "seven_day": {"utilization": 0.41, "resetsAt": 1_795_500_000, "status": "allowed"}
        }
    }});
    assert_eq!(
        hear(dual),
        [
            "quota [Window { id: \"5h\", used_pct: 22, resets_at: Some(1795100000) }, Window { id: \"7d\", used_pct: 41, resets_at: Some(1795500000) }] Some(false)"
        ]
    );
    let flat = json!({"type": "rate_limit_event", "rate_limit_info": {
        "status": "allowed",
        "rateLimitType": "five_hour",
        "utilization": 0.35,
        "resetsAt": 1_795_100_000,
        "isUsingOverage": false
    }});
    assert_eq!(
        hear(flat),
        ["quota [Window { id: \"5h\", used_pct: 35, resets_at: Some(1795100000) }] Some(false)"]
    );
}

#[test]
fn a_command_s_output_is_what_it_printed_as_the_adapter_gives_it() {
    let provider = record();
    let hear = |result: Value, shell: Value| {
        let mut result = result;
        (result["type"], result["tool_use_id"]) = ("tool_result".into(), "t".into());
        let line = json!({"type": "user", "message": {"content": [result]}, "tool_use_result": shell});
        let heard = Claude::default().heard(&line, &provider);
        let [Heard::Tool(tool)] = <[Heard; 1]>::try_from(heard).unwrap_or_else(|_| panic!("one call")) else {
            panic!("a tool call");
        };
        let shown = tool.output.and_then(crate::output::Tail::shown);
        (tool.exit_code, shown.map(|o| o.text))
    };
    let shell = |out: &str, err: &str| json!({"stdout": out, "stderr": err, "interrupted": false, "isImage": false});
    let with = |mut shell: Value, key: &str, value: Value| {
        shell[key] = value;
        shell
    };
    let text = |t: &str| Some(t.to_owned());
    let none = "(Bash completed with no output)";
    let failed = |content: &str| json!({"content": content, "is_error": true});
    let saved = with(shell("a", ""), "persistedOutputPath", "/tmp/o.txt".into());
    let cases = [
        (json!({"content": "replay"}), shell("replay\n", ""), (Some(0), text("replay"))),
        (json!({"content": "a\nb"}), shell("a", "b"), (Some(0), text("a\nb"))),
        (json!({"content": none}), shell("", ""), (Some(0), None)),
        (failed("Exit code 2\nboom"), json!("Error: Exit code 2\nboom"), (Some(2), text("boom"))),
        (failed("Exit code 1"), json!("Error: Exit code 1"), (Some(1), None)),
        (failed("Command timed out"), json!("Error"), (None, text("Command timed out"))),
        (
            json!({"content": "x"}),
            with(shell("x", ""), "interrupted", true.into()),
            (None, text("x\n[Command was aborted before completion]")),
        ),
        (
            json!({"content": "a"}),
            with(saved, "persistedOutputSize", 90_000.into()),
            (Some(0), text("a\n[Output truncated (90000 bytes total): full output saved to /tmp/o.txt]")),
        ),
        (
            json!({"content": [{"type": "text", "text": "Running in background"}]}),
            with(shell("", ""), "backgroundTaskId", "b1".into()),
            (Some(0), text("Running in background")),
        ),
        (json!({}), Value::Null, (None, None)),
    ];
    for (result, shell, want) in cases {
        assert_eq!(hear(result.clone(), shell), want, "{result}");
    }
}

#[test]
fn mcp_servers_become_claudes_mcp_config() {
    let servers = [
        json!({"name": "fs", "command": "fs-mcp", "args": ["--ro"], "env": [{"name": "K", "value": "V"}]}),
        json!({"type": "http", "name": "web", "url": "https://example.com/mcp",
            "headers": [{"name": "Authorization", "value": "Bearer x"}]}),
    ];
    let text = Claude::default().mcp(&servers);
    let got: Value = serde_json::from_str(&text).unwrap_or_default();
    let want = json!({"mcpServers": {
        "fs": {"type": "stdio", "command": "fs-mcp", "args": ["--ro"], "env": {"K": "V"}},
        "web": {"type": "http", "url": "https://example.com/mcp", "headers": {"Authorization": "Bearer x"}},
    }});
    assert_eq!(got, want);
}

#[test]
fn a_tools_list_reaches_claude_in_its_own_forms_with_no_key_in_either() {
    use crate::tools::fixture::{Fake, PROXIED, tools};
    use crate::tools::{acp, can, config, plan};
    use shed_proto::Via::{Direct, Proxy};
    let acp_record = record();
    let planned = plan(&tools(), can(&acp_record, Path::new("/no/state.json")), &Fake);
    let vias: Vec<_> = planned.servers.iter().map(|(s, v)| (s.name.as_str(), *v)).collect();
    assert_eq!(
        vias,
        [("open", Direct), ("filtered", Proxy), ("keyed", Proxy), ("files", Direct)]
    );
    let servers = acp(&planned.servers, &PROXIED);
    let stream = Provider {
        driver: shed_proto::DriverKind::Stream,
        ..acp_record.clone()
    };
    let text = config(&stream, &servers);
    let claude: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(
        claude["mcpServers"]["keyed"],
        json!({"type": "stdio", "command": "/bin/shed", "args": ["mcp", "proxy", "lane", "keyed"],
               "env": {"SHED_SOCKET": "/run/shed.sock"}})
    );
    assert_eq!(
        claude["mcpServers"]["open"],
        json!({"type": "http", "url": "https://open.example/mcp", "headers": {"X-Plain": "yes"}})
    );
    assert_eq!(config(&acp_record, &servers), Value::from(servers).to_string());
}
