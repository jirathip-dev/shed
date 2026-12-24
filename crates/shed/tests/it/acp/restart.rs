use std::io::Read as _;
use std::process::Command;

use serde_json::{Value, json};

use shed_client::Conn;
use shed_core::proctree;
use shed_server::Paths;
use shed_server::proto::{Handover, Method};

use super::{first_turn, ok, start_fake, stop, until};
use crate::agent::FAKE;
use crate::common::{self, Process, Server, temp_dir};

#[test]
fn a_lane_runs_on_across_a_serve_restart_and_its_client_reattaches() {
    let dir = temp_dir("acp-restart");
    let mut server = Server::start(&dir);
    start_fake(&dir, "r", "fake");
    let before: Value = serde_json::from_str(&ok(&dir, &["get", "r"])).expect("JSON");
    ok(&dir, &["send", "r", "busy"]);
    ok(
        &dir,
        &["wait", "r", "--until", "working", "done", "--timeout", "60"],
    );
    stop(&mut server);
    server.1.advance(std::time::Duration::from_secs(3));
    let _server = Server::start(&dir);
    let after: Value = serde_json::from_str(&ok(&dir, &["get", "r"])).expect("JSON");
    assert!(
        matches!(after["flow"]["state"].as_str(), Some("running" | "done")),
        "{after}"
    );
    assert_eq!(after["pid"], before["pid"]);
    until(&dir, "r", "done");
    assert_eq!(
        ok(&dir, &["read", "r"]),
        "> busy\n[tool] Build (completed)\nbusy done\n"
    );
    ok(&dir, &["send", "r", "hi"]);
    until(&dir, "r", "done");
    assert!(ok(&dir, &["read", "r"]).ends_with("> hi\nyou said: hi\n"));
    ok(&dir, &["kill", "r"]);
}

#[test]
fn a_lane_saved_by_the_previous_release_is_taken_back_takes_a_turn_and_closes_on_rm() {
    let dir = temp_dir("acp-old-release");
    let mut server = Server::start(&dir);
    let closed = dir.join("closed");
    let fake = [
        FAKE,
        "--sessions",
        "--closed",
        closed.to_str().expect("utf-8"),
    ];
    let run = ["run", "--name", "old", "--acp", "fake", "--"];
    ok(&dir, &[&run[..], &fake].concat());
    let ready = [
        "wait",
        "old",
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(&dir, &ready);
    let before: Value = serde_json::from_str(&ok(&dir, &["get", "old"])).expect("JSON");
    stop(&mut server);
    let paths = Paths::in_dir(&dir);
    let at = |p: &std::path::Path| p.to_str().expect("utf-8").to_owned();
    let old = [
        before["cmd"][0].as_str().expect("the binary").to_owned(),
        "acp-bridge".to_owned(),
        "--socket".to_owned(),
        at(&paths.socket),
        "--state".to_owned(),
        at(&paths.state),
        "--policy".to_owned(),
        "ask".to_owned(),
        "--agent".to_owned(),
        "fake".to_owned(),
        "--providers".to_owned(),
        at(&paths.providers()),
        "--".to_owned(),
    ];
    let old: Vec<String> = old.into_iter().chain(fake.map(str::to_owned)).collect();
    let mut file: Value =
        serde_json::from_slice(&std::fs::read(&paths.state).expect("state")).expect("JSON");
    file["terminals"][0]["cmd"] = json!(old);
    std::fs::write(&paths.state, file.to_string()).expect("state written");
    let _server = Server::start(&dir);
    let after: Value = serde_json::from_str(&ok(&dir, &["get", "old"])).expect("JSON");
    assert_eq!(
        (&after["flow"]["state"], &after["pid"], &after["cmd"]),
        (&json!("running"), &before["pid"], &json!(old))
    );
    first_turn(&dir, "old");
    assert!(ok(&dir, &["read", "old"]).ends_with("> hi\nyou said: hi\n"));
    ok(&dir, &["kill", "old"]);
    assert_eq!(ok(&dir, &["rm", "old"]), "old removed\n");
    assert_eq!(
        std::fs::read_to_string(&closed).ok().as_deref(),
        Some("sess-1\n")
    );
}

#[test]
fn a_lane_whose_bridge_died_while_serve_was_down_comes_back_exited() {
    let dir = temp_dir("acp-gone");
    let mut server = Server::start(&dir);
    start_fake(&dir, "gone", "fake");
    start_fake(&dir, "live", "fake");
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "gone"])).expect("JSON");
    let pid = info["pid"].as_i64().and_then(|p| i32::try_from(p).ok());
    let pid = pid.expect("a pid");
    stop(&mut server);
    proctree::kill_group(pid);
    common::eventually("the bridge to end", || proctree::gone(pid));
    let _server = Server::start(&dir);
    let state = |name| {
        let info: Value = serde_json::from_str(&ok(&dir, &["get", name])).expect("JSON");
        info["flow"]["state"].clone()
    };
    assert!(
        matches!(state("gone").as_str(), Some("exited" | "gone")),
        "{}",
        state("gone")
    );
    assert_eq!(state("live"), json!("running"));
    ok(&dir, &["kill", "live"]);
}

#[test]
fn lanes_saved_without_their_protocol_do_not_block_a_handover() {
    let dir = temp_dir("acp-unsaved-speaks");
    let sleepy = [("SHED_ACP_HIBERNATE_AFTER", "1")];
    let mut server = Process::with_env(&dir, "3600", &sleepy);
    let agent = crate::python_agent();
    let agent = ["python3", agent.to_str().expect("utf-8")];
    let history = dir.join("history.jsonl");
    let history = ["--history", history.to_str().expect("utf-8")];
    for (name, more) in [("h", &history[..]), ("l", &[])] {
        let run = ["run", "--name", name, "--acp", "fake", "--"];
        ok(&dir, &[&run[..], &agent, more].concat());
        let ready = ["wait", name, "--output", "ACP session ready"];
        ok(&dir, &[&ready[..], &["--timeout", "60"]].concat());
    }
    ok(&dir, &["send", "h", "hi"]);
    let replied = ["wait", "h", "--output", "you said: hi", "--timeout", "60"];
    ok(&dir, &replied);
    until(&dir, "h", "hibernated");
    let pid = server.0.id().to_string();
    let sent = Command::new("kill").args(["-TERM", &pid]).status();
    assert!(sent.expect("kill runs").success());
    server.0.wait().expect("shed serve stops");
    let state = Paths::in_dir(&dir).state;
    let mut file: Value =
        serde_json::from_slice(&std::fs::read(&state).expect("state")).expect("JSON");
    for t in file["terminals"].as_array_mut().expect("terminals") {
        assert!(
            t.as_object_mut()
                .expect("a terminal")
                .remove("speaks")
                .is_some()
        );
    }
    std::fs::write(&state, file.to_string()).expect("state written");
    let _server = Process::start(&dir);
    let mut conn = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let build = conn.server().build.clone();
    let handed: Handover = conn
        .call(Method::Handover, &json!({ "build": build }))
        .expect("an old lane does not block the handover");
    assert_eq!(handed.terminals, 2);
    let (mut old, _writer) = conn.split();
    old.read_to_end(&mut Vec::new())
        .expect("the old image closes its connections");
    ok(&dir, &["send", "h", "again"]);
    until(&dir, "h", "done");
    assert!(ok(&dir, &["read", "h"]).ends_with("> again\nyou said: again\n"));
    ok(&dir, &["send", "l", "hi"]);
    until(&dir, "l", "done");
    ok(&dir, &["kill", "h"]);
    ok(&dir, &["kill", "l"]);
}

#[test]
fn a_lane_that_speaks_an_older_protocol_still_blocks_a_handover() {
    let dir = temp_dir("acp-old-speaks");
    let mut server = Server::start(&dir);
    start_fake(&dir, "old", "fake");
    stop(&mut server);
    let state = Paths::in_dir(&dir).state;
    let mut file: Value =
        serde_json::from_slice(&std::fs::read(&state).expect("state")).expect("JSON");
    file["terminals"][0]["speaks"] = json!(0);
    std::fs::write(&state, file.to_string()).expect("state written");
    let _server = Server::start(&dir);
    let mut conn = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let build = conn.server().build.clone();
    let refused = conn
        .call::<_, Handover>(Method::Handover, &json!({ "build": build }))
        .expect_err("an older bridge is refused");
    assert!(
        refused
            .to_string()
            .contains("ACP terminal old speaks protocol 0, the binary"),
        "{refused}"
    );
    ok(&dir, &["kill", "old"]);
}
