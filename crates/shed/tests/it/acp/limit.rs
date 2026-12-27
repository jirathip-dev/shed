use std::path::Path;

use serde_json::{Value, json};
use shed_core::clock::unix_now;
use shed_host::Paths;

use super::login::{ends, kept, prompt, replay, turn};
use super::{events_until, reported};
use crate::common::{Server, eventually, temp_dir};

const LIMIT: &str = "You\u{2019}ve hit your usage limit. Visit https://example.com/usage to purchase \
    more credits or try again at Dec 28th, 2099 6:47 PM.";
const HOLD: u64 = 5400;
const REFUSED: &str = "Your access token could not be refreshed. Please log out and sign in again.";

fn record(dir: &Path, text: &str) {
    let providers = Paths::in_dir(dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    std::fs::write(providers.join("codex.toml"), text).expect("write the record");
}

#[test]
fn only_a_real_limit_ends_the_turn_rate_limited_and_marks_the_account() {
    let dir = temp_dir("acp-limit");
    let silent = "[usage]\ncommand = \"true\"\nfresh = 300\nwindows = []\n";
    record(&dir, &format!("{silent}hold = {HOLD}\n"));
    let _server = Server::start(&dir);
    let review = "1. `limits.rs:40`: the banner says \"You've hit your usage limit.\" too early.\n\
        2. No test covers it.\n\nVERDICT: FAIL";
    let half = format!("I read half of the change.\n\n{LIMIT}\n\n");
    let ended = json!({"result": {"stopReason": "end_turn"}});
    let failed = json!({"error": {"code": -32603, "message": "Internal error",
        "data": {"message": LIMIT, "codexErrorInfo": "usageLimitExceeded"}}});
    let cases = [
        ("quoted", review, &ended, None),
        ("only", LIMIT, &ended, Some("end_turn")),
        ("half", &half, &ended, Some("end_turn")),
        ("failed", &half, &failed, Some("rate_limited")),
    ];
    for (lane, said, end, limited) in cases {
        let file = turn(&dir, lane, &[said], end);
        let start = unix_now();
        replay(&dir, lane, ("codex-acp", "codex", lane), &file);
        prompt(&dir, lane);
        let events = events_until(&dir, lane, |e| e["event"] == "reply");
        let reply: Value = serde_json::from_str(events.last().expect("a reply")).expect("JSON");
        assert_eq!(reply["text"], said, "{lane}");
        assert_eq!(
            reply["stop_reason"],
            limited.unwrap_or("end_turn"),
            "{lane}"
        );
        let until = || kept(&dir, "codex", lane)["limited_until"].clone();
        if limited.is_some() {
            ends(&dir, lane, "rate-limited");
            assert_eq!(reported(&dir, lane)["note"], "Dec 28th, 2099 6:47 PM");
            eventually("the account's mark", || until().is_u64());
            let held = start + HOLD..=unix_now() + HOLD;
            let until = until().as_u64().expect("seconds");
            assert!(held.contains(&until), "{lane}: {until} in {held:?}");
        } else {
            ends(&dir, lane, "done");
            assert_eq!(until(), Value::Null, "{lane}");
        }
    }
}

#[test]
fn a_limit_anywhere_in_an_error_keeps_the_reset_beside_it() {
    let dir = temp_dir("acp-limit-code");
    let _server = Server::start(&dir);
    let code = "usageLimitExceeded";
    let line = "You've hit your usage limit, try again at 2099-12-28T18:47:00Z.";
    let bare = "Try again at 2099-12-28T18:47:00Z.";
    let blank = "You've hit your usage limit, try again at ";
    let vague = "usageLimitExceeded: try again in a moment.";
    let coded = json!({"message": bare, "codexErrorInfo": code});
    let cases = [
        ("line", code, json!({"message": line})),
        ("bare", code, json!({"message": bare})),
        ("object", "Internal error", json!({"error": coded})),
        ("array", "Internal error", json!({"errors": [1, [coded]]})),
        ("list", "Internal error", json!([line])),
        ("blank", blank, coded.clone()),
        ("both", "Internal error", json!([blank, line])),
        ("vague", vague, json!({"debug": {"message": bare}})),
    ];
    for (lane, message, data) in cases {
        let failed = json!({"error": {"code": -32603, "message": message, "data": data}});
        let file = turn(&dir, lane, &["half"], &failed);
        replay(&dir, lane, ("codex-acp", "codex", lane), &file);
        prompt(&dir, lane);
        ends(&dir, lane, "rate-limited");
        assert_eq!(reported(&dir, lane)["note"], "2099-12-28T18:47:00Z");
        let until = || kept(&dir, "codex", lane)["limited_until"].clone();
        eventually("the account's mark", || !until().is_null());
        assert_eq!(until(), 4_102_166_820_u64, "{lane}");
    }
}

#[test]
fn only_a_time_still_ahead_is_an_errors_reset() {
    let dir = temp_dir("acp-limit-reset");
    let silent = "[usage]\ncommand = \"true\"\nfresh = 300\nwindows = []\n";
    record(&dir, &format!("{silent}hold = {HOLD}\n"));
    let _server = Server::start(&dir);
    let ahead = "2099-01-01T00:00:00Z";
    let cases = [
        ("past", "try again at 2025-01-01T00:00:00Z", None, HOLD),
        (
            "desk",
            "try again at the help desk. INTERNAL_DIAGNOSTIC",
            None,
            HOLD,
        ),
        ("span", "try again in 2h 5m.", Some("in 2h 5m"), 7500),
        (
            "twice",
            "try again at noon or try again at 2099-01-01T00:00:00Z",
            Some(ahead),
            0,
        ),
    ];
    for (lane, told, note, hold) in cases {
        let data = json!({"codexErrorInfo": "usageLimitExceeded", "debug": {"last": told}});
        let failed = json!({"error": {"code": -32603, "message": "Internal error", "data": data}});
        let file = turn(&dir, lane, &["half"], &failed);
        let start = unix_now();
        replay(&dir, lane, ("codex-acp", "codex", lane), &file);
        prompt(&dir, lane);
        ends(&dir, lane, "rate-limited");
        let shown = reported(&dir, lane);
        assert_eq!(shown["note"].as_str(), note, "{lane}: {shown}");
        let until = || kept(&dir, "codex", lane)["limited_until"].clone();
        eventually("the account's mark", || until().is_u64());
        let until = until().as_u64().expect("seconds");
        let held = match hold {
            0 => 4_070_908_800..=4_070_908_800,
            _ => start + hold..=unix_now() + hold,
        };
        assert!(held.contains(&until), "{lane}: {until} in {held:?}");
    }
}

#[test]
fn a_login_failure_beside_a_limit_marks_only_the_login() {
    let dir = temp_dir("acp-limit-login");
    record(&dir, "auth_failures = [\"Login expired\"]\n");
    let _server = Server::start(&dir);
    let quoted = "The review names `usageLimitExceeded` and \"You've hit your usage limit.\"\n\
        Login expired";
    let ended = json!({"result": {"stopReason": "end_turn"}});
    let failed = json!({"error": {"code": -32000, "message": "Authentication required",
        "data": {"message": LIMIT, "codexErrorInfo": "usageLimitExceeded"}}});
    let limit = json!({"message": LIMIT, "codexErrorInfo": "usageLimitExceeded"});
    let provider = json!({"error": {"code": -32603, "message": REFUSED,
        "data": {"debug": limit}}});
    let in_data = json!({"error": {"code": -32603, "message": "Internal error",
        "data": {"message": REFUSED, "codexErrorInfo": "usageLimitExceeded"}}});
    let told = format!("auth: {REFUSED}");
    let cases = [
        ("quoted", quoted, &ended, "auth: Login expired"),
        ("refused", "half", &failed, "auth: Authentication required"),
        ("provider", "half", &provider, &told),
        ("in-data", "half", &in_data, &told),
    ];
    for (lane, said, end, note) in cases {
        let file = turn(&dir, lane, &[said], end);
        replay(&dir, lane, ("codex-acp", "codex", lane), &file);
        prompt(&dir, lane);
        ends(&dir, lane, "error");
        assert_eq!(reported(&dir, lane)["note"], note);
        let account = || kept(&dir, "codex", lane);
        eventually("the account's mark", || !account()["unauthed"].is_null());
        assert_eq!(account()["unauthed"]["session"], lane);
        assert_eq!(account()["limited_until"], Value::Null, "{lane}");
    }
}

#[test]
fn a_login_failure_deep_in_an_error_marks_no_login_and_is_not_told() {
    let dir = temp_dir("acp-limit-deep");
    let _server = Server::start(&dir);
    let old = json!({"debug": {"previous": REFUSED}});
    let mut limit = old.clone();
    limit["message"] = json!(LIMIT);
    let cases = [
        ("healthy", old, "error", "Internal error"),
        ("limit", limit, "rate-limited", "Dec 28th, 2099 6:47 PM"),
    ];
    for (lane, data, state, note) in cases {
        let failed = json!({"error": {"code": -32603, "message": "Internal error", "data": data}});
        let file = turn(&dir, lane, &["half"], &failed);
        replay(&dir, lane, ("codex-acp", "codex", lane), &file);
        prompt(&dir, lane);
        ends(&dir, lane, state);
        assert_eq!(reported(&dir, lane)["note"], note);
        let account = || kept(&dir, "codex", lane);
        if state == "rate-limited" {
            eventually("the account's mark", || account()["limited_until"].is_u64());
        }
        assert_eq!(account()["unauthed"], Value::Null, "{lane}");
    }
}
