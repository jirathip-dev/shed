use std::path::Path;

use serde_json::{Value, json};

use super::{events_until, fake_agent, ok, shed, start_fake, until};
use crate::common::{self, Server, temp_dir};

fn started(dir: &Path, name: &str) {
    let agent = fake_agent();
    let label = format!("run={name}");
    let run = [
        "run", "--name", name, "--label", &label, "--acp", "fake", "--",
    ];
    let fake = ["python3", agent.to_str().expect("utf-8"), "--modes"];
    ok(dir, &[&run[..], &fake].concat());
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

fn session(dir: &Path, name: &str) -> Value {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    info["session"].clone()
}

fn modes() -> Value {
    json!([
        ["default", "Default", "Ask before edits"],
        ["plan", "Plan", "Plan only, no edits"],
        ["auto", "Auto", ""]
    ])
}

fn refused(dir: &Path, name: &str, mode: &str) -> String {
    let out = shed(dir, &["mode", name, mode]);
    assert!(!out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn turn(dir: &Path, name: &str, prompt: &str) -> String {
    ok(dir, &["send", name, prompt]);
    until(dir, name, "done");
    ok(dir, &["read", name, "--lines", "1"])
}

#[test]
fn the_offered_modes_show_and_a_switch_by_shed_or_the_agent_is_an_event() {
    let dir = temp_dir("acp-mode");
    let _server = Server::start(&dir);
    started(&dir, "m");
    common::eventually("the modes", || {
        let s = session(&dir, "m");
        s["mode"] == "default" && s["modes"] == modes() && s["capabilities"]["mode"] == true
    });
    ok(&dir, &["mode", "m", "plan"]);
    common::eventually("the switch", || session(&dir, "m")["mode"] == "plan");
    assert_eq!(turn(&dir, "m", "mode auto"), "mode auto\n");
    common::eventually("the agent's switch", || {
        session(&dir, "m")["mode"] == "auto"
    });
    let events = events_until(&dir, "m", |e| e["event"] == "mode" && e["mode"] == "auto");
    let events: Vec<Value> = (events.iter())
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    let shown = events
        .iter()
        .find(|e| e["event"] == "session" && e.get("modes").is_some());
    let shown = shown.expect("a session event");
    assert_eq!(
        (&shown["mode"], &shown["modes"]),
        (&json!("default"), &modes())
    );
    let switched: Vec<&Value> = (events.iter())
        .filter(|e| e["event"] == "mode")
        .map(|e| &e["mode"])
        .collect();
    assert_eq!(switched, [&json!("plan"), &json!("auto")]);
}

#[test]
fn a_mode_not_offered_or_an_agent_without_modes_is_refused_and_nothing_is_sent() {
    let dir = temp_dir("acp-mode-refused");
    let _server = Server::start(&dir);
    started(&dir, "m");
    common::eventually("the modes", || session(&dir, "m")["modes"] == modes());
    assert_eq!(
        refused(&dir, "m", "bypass"),
        "shed: INVALID_PARAMS: m offers no mode bypass: default, plan, auto\n"
    );
    start_fake(&dir, "n", "fake");
    common::eventually("the session", || session(&dir, "n")["id"] == "sess-1");
    assert_eq!(
        refused(&dir, "n", "plan"),
        "shed: INVALID_PARAMS: n's agent offers no modes (capability mode)\n"
    );
    assert_eq!(turn(&dir, "m", "hi"), "you said: hi\n");
    assert_eq!(turn(&dir, "n", "hi"), "you said: hi\n");
    assert_eq!(session(&dir, "m")["mode"], "default");
    assert_eq!(session(&dir, "n").get("mode"), None);
}
