use std::path::Path;

use serde_json::{Value, json};
use shed_client::{Calls as _, Conn};
use shed_host::Paths;
use shed_host::proto::{ErrorCode, Method, SendParams, UploadParams};

use super::{asleep, events_until, ok, ready, reported, shed, sleepy_server, until};
use crate::agent::FAKE;
use crate::common::{Server, temp_dir};

fn start(dir: &Path, name: &str, extra: &[&str]) {
    let label = format!("run={name}");
    let run = ["run", "--name", name, "--label", &label, "--acp", "fake"];
    ok(dir, &[&run[..], &["--", FAKE], extra].concat());
    ready(dir, name);
}

fn told(dir: &Path, name: &str, replies: usize) -> Vec<Value> {
    let seen = std::cell::Cell::new(0);
    let events = events_until(dir, name, |e| {
        seen.set(seen.get() + usize::from(e["event"] == "reply"));
        seen.get() == replies
    });
    let events = events
        .iter()
        .map(|l| serde_json::from_str(l).expect("JSON"));
    events
        .filter(|e: &Value| ["turn", "steer", "reply"].contains(&e["event"].as_str().unwrap()))
        .map(|e| match e["event"].as_str() {
            Some("turn") => json!(["turn", e["prompt"]]),
            Some("steer") => json!(["steer", e["prompt"], e["outcome"]]),
            _ => json!(["reply", e["text"]]),
        })
        .collect()
}

fn joining(dir: &Path, name: &str) {
    ok(dir, &["send", name, "join"]);
    events_until(dir, name, |e| e["event"] == "text");
}

#[test]
fn a_steered_message_joins_the_running_turn_and_is_shown_inside_it() {
    let dir = temp_dir("acp-steer");
    let _server = Server::start(&dir);
    start(&dir, "s", &["--steer"]);
    joining(&dir, "s");
    let said = ok(&dir, &["send", "--steer", "s", "use tabs"]);
    assert_eq!(said, "s joined the running turn\n");
    until(&dir, "s", "done");
    ok(&dir, &["send", "s", "next"]);
    assert_eq!(
        told(&dir, "s", 2),
        [
            json!(["turn", "join"]),
            json!(["steer", "use tabs", "joined"]),
            json!(["reply", "thinking; joined: use tabs"]),
            json!(["turn", "next"]),
            json!(["reply", "you said: next"]),
        ]
    );
    until(&dir, "s", "done");
    let read = ok(&dir, &["read", "s"]);
    let turn = "> join\n>> use tabs\nthinking; joined: use tabs\n> next\nyou said: next\n";
    assert_eq!(read, turn);
    let drawn = ok(&dir, &["read", "s", "--events"]);
    assert!(drawn.contains("» use tabs"), "{drawn}");
}

#[test]
fn a_message_that_finds_no_running_turn_becomes_one_new_turn() {
    let dir = temp_dir("acp-steer-late");
    let _server = Server::start(&dir);
    start(&dir, "s", &["--steer"]);
    joining(&dir, "s");
    let said = ok(&dir, &["send", "--steer", "--json", "s", "late"]);
    let said: Value = serde_json::from_str(&said).expect("JSON");
    assert_eq!(said, json!({"outcome": "new_turn"}));
    let late = [
        json!(["turn", "join"]),
        json!(["reply", "thinking; "]),
        json!(["steer", "late", "new_turn"]),
        json!(["turn", "late"]),
        json!(["reply", "you said: late"]),
    ];
    assert_eq!(told(&dir, "s", 2), late);
    until(&dir, "s", "done");
    let said = ok(&dir, &["send", "--steer", "s", "idle"]);
    assert_eq!(said, "s started a new turn\n");
    let idle = [
        json!(["steer", "idle", "new_turn"]),
        json!(["turn", "idle"]),
        json!(["reply", "you said: idle"]),
    ];
    assert_eq!(told(&dir, "s", 3), [&late[..], &idle].concat());
    assert_eq!(before_turns(&dir, "s", 3), ["working"; 3]);
}

fn before_turns(dir: &Path, name: &str, turns: usize) -> Vec<String> {
    let seen = std::cell::Cell::new(0);
    let events = events_until(dir, name, |e| {
        seen.set(seen.get() + usize::from(e["event"] == "turn"));
        seen.get() == turns
    });
    let (mut state, mut before) = (String::new(), Vec::new());
    for event in events {
        let event: Value = serde_json::from_str(&event).expect("JSON");
        match event["event"].as_str() {
            Some("state") => state = event["state"].as_str().unwrap_or("-").to_owned(),
            Some("turn") => before.push(state.clone()),
            _ => {}
        }
    }
    before
}

#[test]
fn a_message_that_is_not_delivered_says_why_and_is_not_sent_again() {
    let dir = temp_dir("acp-steer-failed");
    let _server = Server::start(&dir);
    start(&dir, "s", &["--steer"]);
    joining(&dir, "s");
    let refused = [
        ("fail", "the agent did not take the message"),
        ("refuse", "Internal error: the session has ended"),
    ];
    for (text, why) in refused {
        let failed = shed(&dir, &["send", "--steer", "s", text]);
        let said = String::from_utf8_lossy(&failed.stderr).into_owned();
        assert!(!failed.status.success(), "{failed:?}");
        let want = format!("s: the message was not delivered: {why}");
        assert!(said.contains(&want), "{said}");
        assert!(!said.contains("NESTED"), "{said}");
        assert_eq!(reported(&dir, "s")["state"], "working");
    }
    for read in [&["read", "s"][..], &["read", "s", "--events"]] {
        let read = ok(&dir, read);
        assert!(read.contains("the session has ended"), "{read}");
        assert!(!read.contains("NESTED"), "{read}");
    }
    ok(&dir, &["cancel", "s"]);
    until(&dir, "s", "done");
    ok(&dir, &["send", "s", "next"]);
    assert_eq!(
        told(&dir, "s", 2),
        [
            json!(["turn", "join"]),
            json!(["steer", "fail", "failed"]),
            json!(["steer", "refuse", "failed"]),
            json!(["reply", "thinking; "]),
            json!(["turn", "next"]),
            json!(["reply", "you said: next"]),
        ]
    );
}

#[test]
fn an_agent_that_does_not_announce_it_is_not_asked_and_the_refusal_names_the_capability() {
    let dir = temp_dir("acp-steer-none");
    let _server = Server::start(&dir);
    start(&dir, "none", &[]);
    start(&dir, "can", &["--steer"]);
    ok(&dir, &["run", "--name", "pty", "--", "cat"]);
    let steer = |name: &str| {
        let info: Value = serde_json::from_str(&ok(&dir, &["get", name])).expect("JSON");
        info["session"]["capabilities"].get("steer").cloned()
    };
    assert_eq!([steer("none"), steer("can")], [None, Some(json!(true))]);
    let client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let before = reported(&dir, "none");
    let framed = "\x1e{\"steer\":{\"text\":\"x\"}}\n";
    let no = "none's agent takes no message into a running turn (capability steer)";
    for (name, text, steer, why) in [
        ("none", "x", true, no),
        ("none", framed, false, no),
        ("pty", "x", true, "pty is not an ACP terminal"),
    ] {
        let params = SendParams {
            name: name.to_owned(),
            text: text.to_owned(),
            steer,
            ..SendParams::default()
        };
        let refused = client.send(&params).expect_err("refused");
        assert_eq!(refused.code(), Some(ErrorCode::InvalidParams));
        assert!(refused.to_string().contains(why), "{refused}");
    }
    let failed = shed(&dir, &["send", "--steer", "none", "x"]);
    let said = String::from_utf8_lossy(&failed.stderr).into_owned();
    assert!(!failed.status.success(), "{failed:?}");
    assert!(said.contains("so nothing was sent"), "{said}");
    assert_eq!(reported(&dir, "none"), before);
    ok(&dir, &["send", "none", "plain"]);
    let plain = [
        json!(["turn", "plain"]),
        json!(["reply", "you said: plain"]),
    ];
    assert_eq!(told(&dir, "none", 1), plain);
}

#[test]
fn a_steered_message_takes_its_attachments_along() {
    let dir = temp_dir("acp-steer-files");
    let _server = Server::start(&dir);
    start(&dir, "s", &["--steer", "--prompt-caps", "embeddedContext"]);
    joining(&dir, "s");
    let client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let file = UploadParams {
        name: "s".to_owned(),
        file: Some("note.txt".to_owned()),
        data: b"the note".to_vec(),
        ..UploadParams::default()
    };
    let steered = SendParams {
        name: "s".to_owned(),
        text: "blocks".to_owned(),
        steer: true,
        id: Some("m1".to_owned()),
        attachments: vec![client.upload(&file).expect("upload").handle],
        ..SendParams::default()
    };
    let sent = client.call_raw(Method::Send, serde_json::to_value(&steered).expect("JSON"));
    assert_eq!(sent.expect("sent"), json!({}));
    let events = events_until(&dir, "s", |e| e["event"] == "reply");
    let steer = events.iter().find(|e| e.contains(r#""event":"steer""#));
    let steer: Value = serde_json::from_str(steer.expect("a steer event")).expect("JSON");
    assert_eq!([&steer["id"], &steer["outcome"]], ["m1", "joined"]);
    let reply = events.last().expect("a reply");
    assert!(reply.contains("'the note'"), "{reply}");
}

#[test]
fn a_steered_message_wakes_a_sleeping_lane_with_a_new_turn() {
    let dir = temp_dir("acp-steer-asleep");
    let server = sleepy_server(&dir);
    let history = dir.join("h.jsonl");
    let history = history.to_str().expect("utf-8");
    start(&dir, "s", &["--steer", "--history", history]);
    ok(&dir, &["send", "s", "hi"]);
    until(&dir, "s", "done");
    asleep(&server.1.clone(), &dir, "s");
    let said = ok(&dir, &["send", "--steer", "s", "wake"]);
    assert_eq!(said, "s started a new turn\n");
    let told = told(&dir, "s", 2);
    let wake = [
        json!(["steer", "wake", "new_turn"]),
        json!(["turn", "wake"]),
        json!(["reply", "you said: wake"]),
    ];
    assert_eq!(told[2..], wake);
}
