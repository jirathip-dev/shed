use std::io::BufRead as _;
use std::path::Path;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_host::Paths;
use shed_host::proto::{EventsParams, Method};

use super::{asleep, events_until, first_turn, ok, ready, until};
use crate::agent::FAKE;
use crate::common::{Server, temp_dir};

fn spares(dir: &Path) -> Vec<(String, Value)> {
    let ls: Value = serde_json::from_str(&ok(dir, &["ls", "--json"])).expect("JSON");
    let ls = ls.as_array().expect("a list").iter();
    let running = ls.filter(|t| {
        matches!(
            t["flow"]["state"].as_str(),
            Some("starting" | "running" | "done" | "asleep")
        )
    });
    let spare = running.filter(|t| t["name"].as_str().is_some_and(|n| n.starts_with(".warm-")));
    spare
        .map(|t| {
            (
                t["name"].as_str().expect("a name").to_owned(),
                t["pid"].clone(),
            )
        })
        .collect()
}

fn start_warm(dir: &Path, name: &str, cwd: &Path, history: &Path) {
    let label = format!("run={name}");
    let cwd = cwd.to_str().expect("utf-8");
    let run = ["run", "--name", name, "--id", name, "--label", &label];
    let cmd = ["--cwd", cwd, "--acp", "fake", "--warm", "--", FAKE];
    let history = history.to_str().expect("utf-8");
    let fake = ["--history", history, "--unique"];
    ok(dir, &[&run[..], &cmd, &fake].concat());
}

#[test]
fn a_warm_spare_is_taken_renamed_and_replaced_within_its_limits_and_hibernates_as_one_session() {
    let dir = temp_dir("acp-warm");
    let history = dir.join("history.jsonl");
    let env = [
        ("SHED_ACP_HIBERNATE_AFTER", "20"),
        ("SHED_WARM_MAX", "1"),
        ("SHED_WARM_IDLE", "60"),
    ];
    let server = Server::with_env(&dir, "0.3", &env);
    let clock = server.1.clone();
    start_warm(&dir, "a", &dir, &history);
    let first = spares(&dir);
    assert_eq!(first.len(), 1, "{first:?}");
    let (spare, pid) = first[0].clone();
    assert_eq!(spare, ".warm-1");
    ready(&dir, &spare);
    let own: Value = serde_json::from_str(&ok(&dir, &["get", &spare])).expect("JSON");
    assert_ne!(own["id"], "a", "a spare is a run of its own");
    start_warm(&dir, "b", &dir, &history);
    let b: Value = serde_json::from_str(&ok(&dir, &["get", "b"])).expect("JSON");
    assert_eq!((&b["pid"], &b["id"]), (&pid, &json!("b")), "b is the spare");
    let id = b["session"]["id"].clone();
    assert!(id.as_str().is_some_and(|id| id.starts_with("sess-")), "{b}");
    assert_eq!(
        (&b["labels"]["run"], &b["session"]["ready_ms"]),
        (&json!("b"), &json!(0))
    );
    let next = spares(&dir);
    assert_eq!(next.len(), 1, "{next:?}");
    assert_eq!(next[0].0, ".warm-2");
    assert_ne!(next[0].1, pid);
    let elsewhere = dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("a second folder");
    start_warm(&dir, "c", &elsewhere, &history);
    assert_eq!(spares(&dir), next, "at most SHED_WARM_MAX spares");

    first_turn(&dir, "b");
    asleep(&clock, &dir, "b");
    ok(&dir, &["send", "b", "more"]);
    until(&dir, "b", "done");
    let b: Value = serde_json::from_str(&ok(&dir, &["get", "b"])).expect("JSON");
    assert_eq!(b["session"]["id"], id);
    assert_eq!(
        ok(&dir, &["read", "b"]),
        "> hi\nyou said: hi\n> more\nyou said: more\n"
    );
    events_until(&dir, "b", |e| {
        e["event"] == "reply" && e["text"] == "you said: more"
    });

    let mut client = Conn::connect(&Paths::in_dir(&dir).socket).expect("connect");
    let all = EventsParams {
        labels: std::collections::BTreeMap::new(),
        since: Some(0),
    };
    let _: Value = client.call(Method::Events, &all).expect("events");
    let (reader, _writer) = client.split();
    let timeout = Some(shed_host::clock::PATIENCE);
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    let killed = std::thread::scope(|s| {
        s.spawn(|| clock.advance(std::time::Duration::from_mins(1)));
        let mut lines = reader.lines().map(|l| l.expect("an event line"));
        lines.find(|l| {
            let e: Value = serde_json::from_str(l).expect("event JSON");
            e["event"] == "killed" && e["name"] == ".warm-2"
        })
    });
    assert!(killed.is_some(), "the idle spare is killed");
    assert_eq!(spares(&dir), [], "no spare left");
    for name in ["a", "b", "c"] {
        let info: Value = serde_json::from_str(&ok(&dir, &["get", name])).expect("JSON");
        assert!(
            matches!(
                info["flow"]["state"].as_str(),
                Some("starting" | "running" | "done" | "asleep")
            ),
            "{name}: {info}"
        );
    }
}

#[test]
fn a_warm_spare_resolved_with_other_mcp_servers_is_not_taken() {
    let dir = temp_dir("acp-warm-mcp");
    let history = dir.join("history.jsonl");
    let env = [("SHED_WARM_MAX", "1"), ("SHED_WARM_IDLE", "30")];
    let _server = Server::with_env(&dir, "0.3", &env);
    ok(&dir, &["mcp", "add", "host-srv", "--", "sh"]);
    let start = |name: &str| {
        let (cwd, label) = (dir.to_str().expect("utf-8"), format!("run={name}"));
        let run = ["run", "--name", name, "--label", &label, "--cwd", cwd];
        let cmd = ["--acp", "fake", "--warm", "--", FAKE];
        let history = history.to_str().expect("utf-8");
        let fake = ["--history", history];
        ok(
            &dir,
            &[&run[..], &cmd, &fake, &["--unique", "--mcp-any"]].concat(),
        );
    };
    start("a");
    let first = spares(&dir);
    assert_eq!(first.len(), 1, "{first:?}");
    let (spare, pid) = first[0].clone();
    let ready = [
        "wait",
        &spare,
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(&dir, &ready);
    ok(&dir, &["mcp", "disable", "host-srv"]);
    start("b");
    let b: Value = serde_json::from_str(&ok(&dir, &["get", "b"])).expect("JSON");
    assert_ne!(
        b["pid"], pid,
        "b must not take a spare holding host-srv: {b}"
    );
    assert_eq!(b["session"].get("mcp_servers"), None, "{b}");
    assert!(
        spares(&dir).iter().any(|(n, _)| *n == spare),
        "the stale spare stays a spare"
    );
}
