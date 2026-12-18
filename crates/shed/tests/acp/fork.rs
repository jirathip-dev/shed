use std::path::Path;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::{ErrorCode, Method, RunParams};

use crate::common::{Server, temp_dir};
use crate::{ok, reported, sleepy_server, until};

const AGENT: &str = r#"import json, sys

log_path, mode = sys.argv[1], sys.argv[2]

def send(msg):
    msg["jsonrpc"] = "2.0"
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()

for line in sys.stdin:
    msg = json.loads(line)
    method, params, rid = msg.get("method"), msg.get("params", {}), msg.get("id")
    sid = params.get("sessionId")
    with open(log_path, "a") as f:
        f.write(f"{method}:{sid}\n" if sid else f"{method}\n")
    if method == "initialize":
        caps = {} if mode == "unsupported" else {"loadSession": True, "sessionCapabilities": {"fork": {}}}
        send({"id": rid, "result": {"protocolVersion": 1, "agentCapabilities": caps, "authMethods": []}})
    elif method == "session/fork":
        if mode == "refuse":
            send({"id": rid, "error": {"code": -32603, "message": "refused"}})
        else:
            child = params["sessionId"] if mode == "same" else "sess-child"
            send({"id": rid, "result": {"sessionId": child}})
    elif method == "session/load":
        send({"id": rid, "result": {}})
    elif method == "session/prompt":
        send({"method": "session/update", "params": {"sessionId": params["sessionId"], "update": {
            "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "ok"}}}})
        send({"id": rid, "result": {"stopReason": "end_turn"}})
    else:
        sys.exit(3)
"#;

fn run_fork(dir: &Path, params: &RunParams) -> Result<Value, shed_client::Error> {
    let mut client = Conn::connect(&Paths::in_dir(dir).socket)?;
    client.call(Method::Run, params)
}

fn agent_cmd(script: &Path, log: &Path, mode: &str) -> Vec<String> {
    vec![
        "python3".to_owned(),
        script.to_str().expect("utf-8").to_owned(),
        log.to_str().expect("utf-8").to_owned(),
        mode.to_owned(),
    ]
}

fn calls(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .expect("call log")
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn fork_rpc_launches_distinct_child_and_wakes_with_load() {
    let dir = temp_dir("acp-fork-wake");
    let script = dir.join("fork_agent.py");
    let log = dir.join("calls.log");
    std::fs::write(&script, AGENT).expect("write fake fork agent");
    let _server = sleepy_server(&dir);
    let params = RunParams {
        name: Some("f".to_owned()),
        acp: Some("fake".to_owned()),
        fork: Some("sess-parent".to_owned()),
        cwd: dir.clone(),
        cmd: agent_cmd(&script, &log, "ok"),
        ..RunParams::default()
    };
    run_fork(&dir, &params).expect("fork launch succeeds");
    ok(
        &dir,
        &[
            "wait",
            "f",
            "--output",
            "ACP session ready",
            "--timeout",
            "10",
        ],
    );
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "f"])).expect("JSON");
    assert_eq!(info["labels"]["lineage.kind"], "fork");
    assert_eq!(info["labels"]["lineage.parent"], "sess-parent");
    assert_eq!(info["session"]["id"], "sess-child");
    assert_eq!(info["session"]["capabilities"]["fork"], true);
    ok(&dir, &["send", "f", "hi"]);
    until(&dir, "f", "done");
    until(&dir, "f", "hibernated");
    ok(&dir, &["send", "f", "again"]);
    until(&dir, "f", "done");
    assert_eq!(
        calls(&log),
        [
            "initialize",
            "session/fork:sess-parent",
            "session/prompt:sess-child",
            "initialize",
            "session/load:sess-child",
            "session/prompt:sess-child",
        ]
    );
}

#[test]
fn fork_rpc_fails_closed_on_refusals_and_bad_options() {
    let dir = temp_dir("acp-fork-refuse");
    let script = dir.join("fork_agent.py");
    std::fs::write(&script, AGENT).expect("write fake fork agent");
    let _server = Server::start(&dir);
    let base = RunParams {
        acp: Some("fake".to_owned()),
        fork: Some("sess-parent".to_owned()),
        cwd: dir.clone(),
        cmd: vec!["true".to_owned()],
        ..RunParams::default()
    };
    for bad in [
        RunParams {
            machine: Some("remote".to_owned()),
            ..base.clone()
        },
        RunParams {
            resume: Some("sess-parent".to_owned()),
            ..base.clone()
        },
        RunParams {
            warm: true,
            ..base.clone()
        },
        RunParams {
            replace: true,
            ..base.clone()
        },
        RunParams {
            acp: None,
            ..base.clone()
        },
        RunParams {
            fork: Some(" ".to_owned()),
            ..base
        },
    ] {
        let err = run_fork(&dir, &bad).expect_err("incompatible fork option rejected");
        assert_eq!(err.code(), Some(ErrorCode::InvalidParams), "{err}");
    }
    for (name, mode, want) in [
        ("u", "unsupported", &["initialize"][..]),
        ("r", "refuse", &["initialize", "session/fork:sess-parent"]),
        ("s", "same", &["initialize", "session/fork:sess-parent"]),
    ] {
        let log = dir.join(format!("{name}.log"));
        let params = RunParams {
            name: Some(name.to_owned()),
            acp: Some("fake".to_owned()),
            fork: Some("sess-parent".to_owned()),
            cwd: dir.clone(),
            cmd: agent_cmd(&script, &log, mode),
            ..RunParams::default()
        };
        run_fork(&dir, &params).expect("spawn starts bridge");
        until(&dir, name, "error");
        let info: Value = serde_json::from_str(&ok(&dir, &["get", name])).expect("JSON");
        assert_eq!(info["session"], json!(null), "{name}: {info}");
        assert_eq!(reported(&dir, name)["state"], "error");
        assert_eq!(calls(&log), want);
    }
}
