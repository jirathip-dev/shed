use std::path::Path;

use serde_json::{Value, json};
use shed_host::providers::Catalog;

use super::{events_until, ok, reported, shed, start_fake};
use crate::common::{Server, eventually, temp_dir};

#[test]
fn an_expired_login_ends_the_turn_as_an_auth_error() {
    let dir = temp_dir("acp-auth");
    let _server = Server::start(&dir);
    start_fake(&dir, "x", "claude-acp");
    let line = "Failed to authenticate: OAuth session expired and could not be refreshed";
    ok(&dir, &["send", "x", "auth"]);
    let until = ["wait", "x", "--until", "done", "waiting-approval", "error"];
    assert_eq!(
        ok(&dir, &[&until[..], &["--timeout", "60"]].concat()),
        "x error\n"
    );
    assert_eq!(
        reported(&dir, "x"),
        json!({"state": "error", "note": format!("auth: {line}"), "from": "reported"})
    );
    let events = events_until(&dir, "x", |e| e["event"] == "reply");
    let reply: Value = serde_json::from_str(events.last().expect("a reply")).expect("JSON");
    assert_eq!(reply["text"], line);
    assert_eq!(reply["stop_reason"], "auth_error");
    start_fake(&dir, "y", "fake");
    ok(&dir, &["send", "y", "auth"]);
    let out = shed(
        &dir,
        &["wait", "y", "--until", "done", "error", "--timeout", "1"],
    );
    assert_eq!(out.status.code(), Some(124), "{out:?}");
}

fn recorded(name: &str) -> String {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = here.join(format!("tests/fixtures/signed-out/{name}.jsonl"));
    file.to_str().expect("utf-8").to_owned()
}

fn replay(dir: &Path, lane: &str, (id, provider, name): (&str, &str, &str), file: &str) {
    let key = dir.join("work.key");
    std::fs::write(&key, "k").expect("write the key");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o600);
    std::fs::set_permissions(&key, mode).expect("chmod");
    let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/replay.py");
    let key = ["--token-file", key.to_str().expect("utf-8")];
    let key = if provider == "deepseek" {
        &key[..]
    } else {
        &[]
    };
    ok(
        dir,
        &[&["account", "add", provider, name][..], key].concat(),
    );
    let label = &format!("run={lane}");
    let run = ["run", "--name", lane, "--label", label, "--acp", id];
    let cmd = ["--account", name, "--", "python3", agent, file];
    ok(dir, &[&run[..], &cmd].concat());
}

fn prompt(dir: &Path, lane: &str) {
    let ready = ["--output", "ACP session ready", "--timeout", "60"];
    ok(dir, &[&["wait", lane][..], &ready].concat());
    ok(dir, &["send", lane, "Reply with the single word: pong"]);
}

fn ends(dir: &Path, lane: &str, state: &str) {
    eventually("the lane's end", || {
        let info: Value = serde_json::from_str(&ok(dir, &["get", lane])).expect("JSON");
        info["reported"]["state"] == state
    });
}

fn mark(dir: &Path, provider: &str, name: &str) -> Value {
    let kept = std::fs::read_to_string(dir.join("accounts/accounts.json"));
    let kept = kept.unwrap_or_else(|_| "{}".to_owned());
    let kept: Value = serde_json::from_str(&kept).expect("JSON");
    kept[format!("{provider}/{name}")]["unauthed"].clone()
}

#[test]
fn every_recorded_login_failure_ends_as_an_auth_error_and_marks_its_account() {
    let dir = temp_dir("rpo");
    let _server = Server::start(&dir);
    let refused = "Your access token could not be refreshed. Please log out and sign in again.";
    let deepseek = "Authentication Fails, Your api key: ****-000 is invalid";
    let cases = [
        (
            "codex-expired",
            "codex-acp",
            "codex",
            false,
            "Authentication required",
        ),
        ("codex-refused", "codex-acp", "codex", false, refused),
        (
            "gemini-none",
            "gemini",
            "gemini",
            false,
            "Gemini API key is missing or not configured.",
        ),
        ("gemini-key", "gemini", "gemini", true, "API_KEY_INVALID"),
        ("opencode-key", "opencode", "deepseek", true, deepseek),
        ("pi-acp-key", "pi-acp", "deepseek", true, deepseek),
    ];
    let fixtures = Path::new(&recorded("x"))
        .parent()
        .expect("a folder")
        .to_owned();
    let count = std::fs::read_dir(fixtures).expect("the fixtures").count();
    assert_eq!(count, cases.len(), "every recording is replayed");
    for (n, (name, id, provider, turn, said)) in cases.into_iter().enumerate() {
        let lane = &format!("o{n}");
        let file = recorded(name);
        let text = std::fs::read_to_string(&file).expect("a recording");
        let found = super::replay::private(&text);
        assert!(found.is_empty(), "{name}: {found:?}");
        replay(&dir, lane, (id, provider, name), &file);
        if turn {
            prompt(&dir, lane);
        }
        ends(&dir, lane, "error");
        let note = reported(&dir, lane)["note"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(
            note.starts_with("auth: ") && note.contains(said),
            "{name}: {note}"
        );
        let marked = mark(&dir, provider, name);
        assert_eq!(marked["session"], **lane, "{name}: {marked}");
    }
}

#[test]
fn a_reply_that_quotes_a_built_in_error_line_ends_its_turn_and_marks_no_account() {
    let dir = temp_dir("rpq");
    let _server = Server::start(&dir);
    let catalog = Catalog::built_in();
    let lines = catalog.iter().map(|e| &e.provider);
    let lines = lines.flat_map(|p| p.auth_errors.iter().map(move |l| (p, l)));
    let mut quoted = 0;
    for (n, (rules, line)) in lines.enumerate() {
        let (lane, provider) = (&format!("q{n}"), rules.agent.as_str());
        let said = format!("Your app logs `{line}` when the key is unset.");
        let half = |text: &str| {
            json!({"out": {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s",
                "update": {"sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": text}}}}})
        };
        let gave =
            |id: u8, result: Value| json!({"out": {"jsonrpc": "2.0", "id": id, "result": result}});
        let asked = |id: u8, method: &str| json!({"in": {"id": id, "method": method}});
        let recording = [
            json!({"recorded": {"protocol": "acp"}}),
            asked(1, "initialize"),
            gave(
                1,
                json!({"protocolVersion": 1, "agentCapabilities": {}, "authMethods": []}),
            ),
            asked(2, "session/new"),
            gave(2, json!({"sessionId": "s"})),
            asked(3, "session/prompt"),
            half(&said),
            half(" Set it."),
            gave(3, json!({"stopReason": "end_turn"})),
        ];
        let file = dir.join(format!("{lane}.jsonl"));
        let lines = recording.map(|l| l.to_string());
        std::fs::write(&file, lines.join("\n") + "\n").expect("write the recording");
        let file = file.to_str().expect("utf-8");
        replay(&dir, lane, (&rules.id, provider, lane), file);
        prompt(&dir, lane);
        let events = events_until(&dir, lane, |e| e["event"] == "reply");
        let reply: Value = serde_json::from_str(events.last().expect("a reply")).expect("JSON");
        assert_eq!(reply["text"], format!("{said} Set it."));
        assert_eq!(reply["stop_reason"], "end_turn");
        ends(&dir, lane, "done");
        assert_eq!(mark(&dir, provider, lane), Value::Null, "{line}");
        quoted += 1;
    }
    assert_eq!(quoted, 4, "every built-in line is quoted");
}
