use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use shed_client::{Calls as _, Conn};
use shed_host::Paths;
use shed_host::proto::{Input, Method, SendParams, Upload, UploadParams, frame};

use super::{
    asleep, events_until, first_turn, is_state, ok, reported, shed, sleepy_server, start_fake,
    start_with_history, until,
};
use crate::agent::FAKE;
use crate::common::{Server, temp_dir};

#[test]
fn cancel_ends_a_turn_mid_way() {
    let dir = temp_dir("acp-cancel");
    let _server = Server::start(&dir);
    let run = [
        "run",
        "--name",
        "c",
        "--label",
        "run=cancel",
        "--acp",
        "fake",
        "--",
    ];
    ok(&dir, &[&run[..], &[FAKE]].concat());
    ok(
        &dir,
        &[
            "wait",
            "c",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    for cancel in [&["cancel", "c"][..], &["keys", "c", "esc"][..]] {
        ok(&dir, &["send", "c", "slow"]);
        let seen = std::cell::Cell::new(0);
        events_until(&dir, "cancel", |e| {
            if e["event"] == "text" {
                seen.set(seen.get() + 1);
            }
            e["event"] == "text" && seen.get() == if cancel[0] == "cancel" { 1 } else { 2 }
        });
        ok(&dir, cancel);
        ok(&dir, &["wait", "c", "--until", "done", "--timeout", "60"]);
        let info: Value = serde_json::from_str(&ok(&dir, &["get", "c"])).expect("JSON");
        assert_eq!(
            info["reported"],
            json!({"state": "done", "note": "cancelled", "from": "reported"})
        );
    }
    assert_eq!(
        ok(&dir, &["read", "c"]),
        "> slow\nthinking\n> slow\nthinking\n"
    );
}

#[test]
fn the_deny_policy_rejects_permission_requests() {
    let dir = temp_dir("acp-deny");
    let _server = Server::start(&dir);
    let args = [
        "run", "--name", "d", "--label", "run=deny", "--acp", "fake", "--policy", "deny", "--",
    ];
    ok(&dir, &[&args[..], &[FAKE]].concat());
    ok(
        &dir,
        &[
            "wait",
            "d",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    ok(&dir, &["send", "d", "tool"]);
    ok(&dir, &["wait", "d", "--until", "done", "--timeout", "60"]);
    let events = events_until(&dir, "deny", is_state("done"));
    let kinds: Vec<Value> = events
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).expect("JSON"))
        .filter(|e| e["event"] == "approved" || e["event"] == "state")
        .map(|e| json!([e["event"], e.get("option").or(e.get("state"))]))
        .collect();
    assert_eq!(
        kinds,
        [
            json!(["state", "working"]),
            json!(["state", "running"]),
            json!(["approved", "reject-once"]),
            json!(["state", "working"]),
            json!(["state", "done"])
        ]
    );
    assert_eq!(
        ok(&dir, &["read", "d"]),
        "> tool\n[tool] Write notes.txt (failed)\ndenied\n"
    );
}

#[test]
fn two_requests_in_flight_are_each_answered_by_id_and_tool_calls_carry_locations_and_raw_input() {
    let dir = temp_dir("acp-two");
    let _server = Server::start(&dir);
    let args = [
        "run", "--name", "w", "--label", "run=two", "--acp", "fake", "--",
    ];
    ok(&dir, &[&args[..], &[FAKE]].concat());
    ok(
        &dir,
        &[
            "wait",
            "w",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    ok(&dir, &["send", "w", "pair"]);
    let asked = std::cell::Cell::new(0);
    let events = events_until(&dir, "two", |e| {
        asked.set(asked.get() + usize::from(e["event"] == "approval_request"));
        asked.get() == 2
    });
    let events: Vec<Value> = events
        .iter()
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    let of = |kind: &str| -> Vec<&Value> { events.iter().filter(|e| e["event"] == kind).collect() };
    let calls = of("tool_call");
    assert_eq!(calls[0]["locations"], json!(["/work/call-a.rs"]));
    assert_eq!(calls[0].get("raw_input"), None, "over 4 KiB: {}", calls[0]);
    assert_eq!(calls[1]["locations"], json!(["/work/call-b.rs"]));
    assert_eq!(calls[1]["raw_input"], json!({"command": "ls -la"}));
    let asks = of("approval_request");
    let ids: Vec<&Value> = asks.iter().map(|a| &a["id"]).collect();
    assert_eq!(ids, [&json!("101"), &json!("102")]);
    let call = &asks[1]["call"];
    assert_eq!(call["toolCallId"], "call-b");
    assert_eq!(call["rawInput"], json!({"command": "ls -la"}));
    assert_eq!(
        call["locations"],
        json!([{"path": "/work/call-b.rs", "line": 3}])
    );
    assert_eq!(call.get("content"), None, "{call}");
    let nested: Vec<&Value> = events
        .iter()
        .filter(|e| e.get("parent_call").is_some())
        .collect();
    assert!(
        nested.is_empty(),
        "no nesting mark, no parent_call: {nested:?}"
    );
    ok(&dir, &["approve", "w", "reject-once", "--request", "102"]);
    ok(&dir, &["approve", "w", "allow-once", "--request", "101"]);
    ok(&dir, &["wait", "w", "--until", "done", "--timeout", "60"]);
    assert_eq!(
        ok(&dir, &["read", "w"]),
        "> pair\n[tool] Edit a.rs (completed)\n[tool] Run ls (failed)\ncall-a allow-once, call-b reject-once\n"
    );
}

#[test]
fn an_agent_that_fails_the_handshake_reports_error() {
    let dir = temp_dir("acp-error");
    let _server = Server::start(&dir);
    let args = [
        "run", "--name", "e", "--acp", "nope", "--", "sh", "-c", "read x",
    ];
    ok(&dir, &args);
    let out = shed(&dir, &["wait", "e", "--until", "error", "--timeout", "60"]);
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "e"])).expect("JSON");
    assert_eq!(
        info["reported"],
        json!({"state": "error", "note": "acp: the agent closed its stdout", "from": "reported"}),
        "{out:?}"
    );
    let missing = shed(&dir, &["run", "--acp", "nope"]);
    let err = String::from_utf8_lossy(&missing.stderr);
    assert!(err.contains("ACP agent nope is not installed"), "{err}");
}

#[test]
fn the_watchdog_ends_a_silent_turn_but_not_a_busy_one() {
    let dir = temp_dir("acp-idle");
    let env = [("SHED_TURN_IDLE_TIMEOUT", "1")];
    let _server = Server::with_env(&dir, "3600", &env);
    start_fake(&dir, "w", "fake");
    let until = [
        "wait",
        "w",
        "--until",
        "done",
        "waiting-approval",
        "error",
        "--timeout",
        "60",
    ];
    ok(&dir, &["send", "w", "busy"]);
    assert_eq!(ok(&dir, &until), "w done\n");
    assert_eq!(
        reported(&dir, "w"),
        json!({"state": "done", "note": "end_turn", "from": "reported"})
    );
    ok(&dir, &["send", "w", "silent"]);
    assert_eq!(ok(&dir, &until), "w error\n");
    assert_eq!(
        reported(&dir, "w"),
        json!({"state": "error", "note": "no response", "from": "reported"})
    );
    assert_eq!(
        ok(&dir, &["read", "w"]),
        "> busy\n[tool] Build (completed)\nbusy done\n> silent\n"
    );
}

#[test]
fn a_v2_only_agent_is_refused_with_a_clear_message() {
    let dir = temp_dir("acp-v2");
    let _server = Server::start(&dir);
    let run = ["run", "--name", "v", "--acp", "fake", "--", FAKE, "--v2"];
    ok(&dir, &run);
    ok(&dir, &["wait", "v", "--until", "error", "--timeout", "60"]);
    let note = reported(&dir, "v")["note"].clone();
    let note = note.as_str().unwrap_or_default();
    assert!(
        note.starts_with("acp: ")
            && note.contains("required ACP protocol version 1 but peer negotiated 2"),
        "{note}"
    );
}

#[test]
fn an_unknown_update_kind_is_skipped() {
    let dir = temp_dir("acp-unknown");
    let _server = Server::start(&dir);
    start_fake(&dir, "u", "fake");
    ok(&dir, &["send", "u", "unknown"]);
    ok(&dir, &["wait", "u", "--until", "done", "--timeout", "60"]);
    let logged = [
        "wait",
        "u",
        "--output",
        "skipped a session/update",
        "--timeout",
        "1",
    ];
    assert_eq!(ok(&dir, &logged), "u output\n");
    assert_eq!(ok(&dir, &["read", "u"]), "> unknown\nstill here\n");
    ok(&dir, &["send", "u", "hi"]);
    ok(&dir, &["wait", "u", "--until", "done", "--timeout", "60"]);
    assert_eq!(
        reported(&dir, "u"),
        json!({"state": "done", "note": "end_turn", "from": "reported"})
    );
}

#[test]
fn each_change_of_the_slash_commands_is_one_session_event() {
    let dir = temp_dir("acp-commands");
    let _server = Server::start(&dir);
    start_fake(&dir, "k", "fake");
    ok(&dir, &["send", "k", "commands"]);
    ok(&dir, &["wait", "k", "--until", "done", "--timeout", "60"]);
    let sessions: Vec<Value> = events_until(&dir, "k", is_state("done"))
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).expect("JSON"))
        .filter(|e| e["event"] == "session")
        .collect();
    let (counted, changes): (Vec<Value>, Vec<Value>) =
        sessions.into_iter().partition(|e| e.get("stats").is_some());
    let commands: Vec<Value> = changes.iter().map(|e| e["commands"].clone()).collect();
    let plan = json!(["plan", "Make a plan", ""]);
    let both = json!([plan, ["review", "Review the diff", "files"]]);
    assert_eq!(commands, [Value::Null, json!([plan]), both.clone()]);
    assert_eq!(counted.len(), 1, "{counted:?}");
    assert_eq!(counted[0]["stats"]["turns"], 1);
    assert_eq!(counted[0]["commands"], both);
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "k"])).expect("JSON");
    assert_eq!(info["session"]["commands"], both);
    assert_eq!(ok(&dir, &["read", "k"]), "> commands\ncommands sent\n");
}

#[test]
fn a_session_sends_its_start_phases_in_order_and_each_turn_its_own() {
    let dir = temp_dir("acp-phases");
    let _server = Server::start(&dir);
    start_fake(&dir, "p", "fake");
    for prompt in ["hi", "more"] {
        ok(&dir, &["send", "p", prompt]);
        ok(&dir, &["wait", "p", "--until", "done", "--timeout", "60"]);
    }
    let replies = std::cell::Cell::new(0);
    let phases: Vec<Value> = events_until(&dir, "p", |e| {
        replies.set(replies.get() + usize::from(e["event"] == "reply"));
        replies.get() == 2
    })
    .iter()
    .map(|l| serde_json::from_str::<Value>(l).expect("JSON"))
    .filter(|e| e["event"] == "phase")
    .collect();
    let names: Vec<&str> = phases.iter().filter_map(|e| e["phase"].as_str()).collect();
    let turn = ["prompted", "first_token"];
    let want = [&["spawned", "ready"][..], &turn, &turn].concat();
    assert_eq!(names, want, "{phases:?}");
    let at: Vec<u64> = phases.iter().filter_map(|e| e["at_ms"].as_u64()).collect();
    assert_eq!(at.len(), phases.len());
    assert!(at.is_sorted(), "{at:?}");
}

fn try_send(dir: &Path, name: &str, text: String, attachments: Vec<String>) -> Option<String> {
    let params = SendParams {
        name: name.to_owned(),
        text,
        attachments,
        ..SendParams::default()
    };
    let mut client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let sent: Result<Value, _> = client.call(Method::Send, &params);
    sent.err().map(|e| e.to_string())
}

fn raw_send(dir: &Path, name: &str, text: String, attachments: Vec<String>) {
    assert_eq!(try_send(dir, name, text, attachments), None);
}

fn wait_replies(dir: &Path, run: &str, want: usize) -> Vec<Value> {
    let seen = std::cell::Cell::new(0);
    events_until(dir, run, |e| {
        seen.set(seen.get() + usize::from(e["event"] == "reply"));
        seen.get() == want
    })
    .iter()
    .map(|l| serde_json::from_str(l).expect("JSON"))
    .collect()
}

fn upload_file(dir: &Path, name: &str, file: &str, data: &[u8]) -> String {
    let up: Upload = Conn::connect(&Paths::in_dir(dir).socket)
        .expect("connect")
        .call(
            Method::Upload,
            &UploadParams {
                name: name.to_owned(),
                file: Some(file.to_owned()),
                handle: None,
                offset: 0,
                data: data.to_vec(),
            },
        )
        .expect("upload");
    up.handle
}

fn of_kind<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events.iter().filter(|e| e["event"] == kind).collect()
}

#[test]
fn bug_830_a_raw_send_is_one_turn_whatever_its_line_ends() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../../shed-server/tests/seeds/bug-830.toml"
    ))
    .expect("seed");
    let dir = temp_dir("acp-send-lines");
    let _server = Server::start(&dir);
    let run = ["run", "--name", "s", "--label", "run=s", "--acp", "fake"];
    let cmd = ["--", FAKE];
    ok(&dir, &[&run[..], &cmd].concat());
    let ready = ["wait", "s", "--output", "ACP session ready"];
    ok(&dir, &[&ready[..], &["--timeout", "60"]].concat());
    let prompts = seed["prompts"].as_array().expect("a list");
    for (n, prompt) in prompts.iter().enumerate() {
        let prompt = prompt.as_str().expect("text");
        raw_send(&dir, "s", prompt.to_owned(), Vec::new());
        let events = wait_replies(&dir, "s", n + 1);
        let turns = of_kind(&events, "turn");
        assert_eq!(turns.len(), n + 1, "{prompt:?}: {turns:?}");
        assert_eq!(turns[n]["prompt"], prompt);
    }
}

#[test]
fn raw_send_frames_unframed_multiline_prompts_and_passes_control_frames() {
    let dir = temp_dir("acp-send-frame");
    let _server = Server::start(&dir);
    let run = [
        "run",
        "--name",
        "s",
        "--label",
        "run=s",
        "--acp",
        "fake",
        "--",
        FAKE,
        "--prompt-caps",
        "embeddedContext",
    ];
    ok(&dir, &run);
    ok(
        &dir,
        &[
            "wait",
            "s",
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ],
    );
    raw_send(&dir, "s", "line 1\nline 2".to_owned(), Vec::new());
    let events = wait_replies(&dir, "s", 1);
    let (turns, replies) = (of_kind(&events, "turn"), of_kind(&events, "reply"));
    assert_eq!(turns.len(), 1, "{turns:?}");
    assert_eq!(turns[0]["prompt"], "line 1\nline 2");
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0]["text"], "you said: line 1\nline 2");
    let handle = upload_file(&dir, "s", "note.txt", b"attached body");
    raw_send(&dir, "s", "blocks first\nsecond".to_owned(), vec![handle]);
    let events = wait_replies(&dir, "s", 2);
    assert_eq!(
        of_kind(&events, "turn")[1]["prompt"],
        "blocks first\nsecond"
    );
    let reply = of_kind(&events, "reply")[1]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(
        reply.starts_with("resource text/plain ") && reply.contains("'attached body'"),
        "{reply}"
    );
    raw_send(
        &dir,
        "s",
        frame(&Input::Model("smart".to_owned())),
        Vec::new(),
    );
    events_until(&dir, "s", |e| {
        e["event"] == "session" && e["model"] == "smart"
    });
    raw_send(
        &dir,
        "s",
        frame(&Input::Prompt("after model\nline 2".to_owned())),
        Vec::new(),
    );
    let events = wait_replies(&dir, "s", 3);
    assert_eq!(of_kind(&events, "turn")[2]["prompt"], "after model\nline 2");
    assert_eq!(
        of_kind(&events, "reply")[2]["text"],
        "[smart] you said: after model\nline 2"
    );
    raw_send(&dir, "s", "tool".to_owned(), Vec::new());
    events_until(&dir, "s", |e| e["event"] == "approval_request");
    let approve = Input::Approve {
        option: "allow-once".to_owned(),
        request: None,
    };
    raw_send(&dir, "s", frame(&approve), Vec::new());
    let events = wait_replies(&dir, "s", 4);
    assert_eq!(of_kind(&events, "reply")[3]["text"], "wrote notes.txt");
    raw_send(&dir, "s", "slow".to_owned(), Vec::new());
    events_until(&dir, "s", |e| {
        e["event"] == "text" && e["text"] == "thinking"
    });
    raw_send(&dir, "s", frame(&Input::Cancel), Vec::new());
    let events = wait_replies(&dir, "s", 5);
    assert_eq!(of_kind(&events, "turn").len(), 5);
    assert_eq!(of_kind(&events, "reply")[4]["stop_reason"], "cancelled");
}

#[test]
fn raw_send_rejects_a_broken_frame_and_keeps_del_in_a_prompt() {
    let dir = temp_dir("acp-send-broken");
    let _server = Server::start(&dir);
    start_ready(&dir);
    let broken = try_send(&dir, "s", "\x1epartial".to_owned(), Vec::new());
    assert!(broken.is_some_and(|e| e.contains("not whole frames")));
    raw_send(&dir, "s", "next".to_owned(), Vec::new());
    let events = wait_replies(&dir, "s", 1);
    assert_eq!(of_kind(&events, "turn")[0]["prompt"], "next");
    assert_eq!(of_kind(&events, "reply")[0]["text"], "you said: next");
    raw_send(&dir, "s", "a\x7fb\nc".to_owned(), Vec::new());
    let events = wait_replies(&dir, "s", 2);
    assert_eq!(of_kind(&events, "turn")[1]["prompt"], "a\x7fb\nc");
    let framed = frame(&Input::Prompt("d\x7fe".to_owned()));
    raw_send(&dir, "s", framed.replace("\\u007f", "\x7f"), Vec::new());
    let events = wait_replies(&dir, "s", 3);
    assert_eq!(of_kind(&events, "turn")[2]["prompt"], "d\x7fe");
    assert_eq!(of_kind(&events, "turn").len(), 3);
}

fn type_in(dir: &Path, name: &str, text: &str) {
    let client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let typed = client.call_raw(Method::Input, json!({"terminal": name, "text": text}));
    assert_eq!(typed.expect("terminal.input"), json!({}));
}

fn start_ready(dir: &Path) {
    ok(
        dir,
        &[
            "run", "--name", "s", "--label", "run=s", "--acp", "fake", "--", FAKE,
        ],
    );
    let ready = [
        "wait",
        "s",
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(dir, &ready);
}

#[test]
fn raw_send_waits_for_a_persons_unsent_line_on_an_acp_lane() {
    let dir = temp_dir("acp-send-draft");
    let _server = Server::start(&dir);
    start_ready(&dir);
    type_in(&dir, "s", "unsent draft");
    let held = SendParams {
        name: "s".to_owned(),
        text: "one\ntwo".to_owned(),
        draft_wait: Some(1),
        ..SendParams::default()
    };
    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    for when in ["before the draft expires", "after it has expired"] {
        let held: Result<Value, _> = client.call(Method::Send, &held);
        let held = held
            .expect_err("a person's draft holds the send")
            .to_string();
        assert!(
            held.contains("unsent line held this send"),
            "{when}: {held}"
        );
    }
    type_in(&dir, "s", " line\r");
    raw_send(&dir, "s", "next\nline".to_owned(), Vec::new());
    let events = wait_replies(&dir, "s", 2);
    let turns: Vec<&Value> = of_kind(&events, "turn")
        .into_iter()
        .map(|t| &t["prompt"])
        .collect();
    assert_eq!(turns, [&json!("unsent draft line"), &json!("next\nline")]);
}

#[test]
fn bug_927_shed_send_honours_draft_wait_on_an_acp_lane() {
    let dir = temp_dir("acp-send-draft-wait");
    let _server = Server::start(&dir);
    start_ready(&dir);
    ok(&dir, &["send", "s", "first"]);
    ok(&dir, &["wait", "s", "--until", "done", "--timeout", "60"]);
    let before = reported(&dir, "s");
    type_in(&dir, "s", "unsent draft");
    let held = shed(&dir, &["send", "--draft-wait", "1", "s", "held"]);
    let why = String::from_utf8_lossy(&held.stderr).into_owned();
    assert!(!held.status.success(), "{held:?}");
    assert!(why.contains("held this send for 1 s"), "{why}");
    assert_eq!(before["state"], "done", "{before}");
    assert_eq!(reported(&dir, "s"), before);
    ok(&dir, &["send", "--draft-wait", "0", "s", "at once"]);
    wait_replies(&dir, "s", 2);
    type_in(&dir, "s", " line\r");
    let events = wait_replies(&dir, "s", 3);
    let turns: Vec<&Value> = of_kind(&events, "turn")
        .into_iter()
        .map(|t| &t["prompt"])
        .collect();
    let want = ["first", "at once", "unsent draft line"];
    assert_eq!(turns, want.map(|t| json!(t)).iter().collect::<Vec<_>>());
}

fn shows(dir: &Path, name: &str) -> [Value; 2] {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    [info["reported"].clone(), info["flow"].clone()]
}

fn refused_over_a_draft(dir: &Path, name: &str) {
    let held = shed(dir, &["send", "--draft-wait", "1", name, "held"]);
    let why = String::from_utf8_lossy(&held.stderr).into_owned();
    assert!(!held.status.success(), "{held:?}");
    assert!(why.contains("held this send for 1 s"), "{why}");
}

fn draft_left_after_a_turn(dir: &Path, name: &str) {
    ok(dir, &["send", name, "slow"]);
    until(dir, name, "working");
    type_in(dir, name, "unsent draft");
    ok(dir, &["keys", name, "esc"]);
    until(dir, name, "done");
}

#[test]
fn bug_927_a_refused_send_leaves_a_done_lanes_flow_as_it_was() {
    let dir = temp_dir("acp-send-held-done");
    let _server = Server::start(&dir);
    start_ready(&dir);
    draft_left_after_a_turn(&dir, "s");
    let before = shows(&dir, "s");
    assert_eq!(before[1]["state"], "done", "{before:?}");
    refused_over_a_draft(&dir, "s");
    assert_eq!(shows(&dir, "s"), before);
    ok(&dir, &["send", "--draft-wait", "0", "s", "at once"]);
    wait_replies(&dir, "s", 2);
}

#[test]
fn bug_927_a_refused_send_leaves_a_sleeping_lane_asleep_and_never_stuck() {
    let dir = temp_dir("acp-send-held-asleep");
    let server = sleepy_server(&dir);
    let clock = server.1.clone();
    start_with_history(&dir, "h", &dir.join("h.jsonl"), &[]);
    first_turn(&dir, "h");
    draft_left_after_a_turn(&dir, "h");
    asleep(&clock, &dir, "h");
    let before = shows(&dir, "h");
    assert_eq!(before[1]["state"], "asleep", "{before:?}");
    refused_over_a_draft(&dir, "h");
    assert_eq!(shows(&dir, "h"), before);
    clock.advance(Duration::from_secs(200));
    assert_eq!(shows(&dir, "h"), before);
    ok(&dir, &["send", "--draft-wait", "0", "h", "wake"]);
    let events = wait_replies(&dir, "h", 3);
    assert!(of_kind(&events, "stuck").is_empty(), "{events:?}");
    until(&dir, "h", "done");
}

#[test]
fn ctrl_u_drops_a_persons_unsent_line_before_a_send() {
    let dir = temp_dir("acp-send-ctrl-u");
    let _server = Server::start(&dir);
    start_ready(&dir);
    type_in(&dir, "s", "discard me");
    type_in(&dir, "s", "\x15");
    raw_send(&dir, "s", "line one\nline two".to_owned(), Vec::new());
    let events = wait_replies(&dir, "s", 1);
    let turns: Vec<&Value> = of_kind(&events, "turn")
        .into_iter()
        .map(|t| &t["prompt"])
        .collect();
    assert_eq!(turns, [&json!("line one\nline two")]);
}
