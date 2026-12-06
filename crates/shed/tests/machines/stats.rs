use std::process::Stdio;

use serde_json::{Value, json};

use crate::common::{self, temp_dir};
use crate::{fault, link, linked, ok, shed_on};

#[test]
fn machine_stats_here_and_over_the_held_link_and_a_link_not_up_answers_no_link_at_once() {
    let root = temp_dir("machine-stats");
    let _servers = linked(&root);
    let shed = |args: &[&str]| {
        let out = shed_on(&root, args)
            .stderr(Stdio::null())
            .output()
            .expect("shed runs");
        let json = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        (out.status.code(), json)
    };
    assert_eq!(
        shed(&["run", "--name", "a", "--", "sleep", "30"]).0,
        Some(0)
    );
    assert_eq!(shed(&["state", "a", "working"]).0, Some(0));
    assert_eq!(shed(&["run", "--name", "b", "--", "true"]).0, Some(0));
    common::eventually("b exits", || {
        shed(&["--json", "get", "b"]).1["state"] == "exited"
    });
    let check = |s: &Value| {
        assert!(s["at"].as_u64().expect("at") > 1_700_000_000, "{s}");
        assert!(s["load_per_cpu"].as_f64().expect("load") >= 0.0, "{s}");
        assert!(
            s["mem_pressure_pct"].as_u64().expect("memory") <= 100,
            "{s}"
        );
        assert!(s["swap_used_mb"].is_u64(), "{s}");
        assert!(s["disk_free_mb"].as_u64().expect("disk") > 0, "{s}");
        assert!(s["cpus"].as_u64().expect("cpus") >= 1, "{s}");
        assert!(s["uptime_s"].as_u64().expect("uptime") > 0, "{s}");
    };
    let (code, here) = shed(&["--json", "machine", "stats", "--since", "0"]);
    assert_eq!(code, Some(0));
    check(&here);
    assert_eq!(here["terminals"], json!({"working": 1, "exited": 1}));
    let history = here["history"].as_array().expect("history");
    assert_eq!(history.len(), 1, "{here}");
    check(&history[0]);
    assert_eq!(history[0]["terminals"], json!({}));
    let (code, without) = shed(&["--json", "machine", "stats"]);
    assert_eq!(code, Some(0));
    assert!(without.get("history").is_none(), "{without}");

    let there = ok(&root, &["--json", "--on", "box", "machine", "stats"]);
    let there: Value = serde_json::from_str(&there).expect("JSON");
    check(&there);
    assert_eq!(there["terminals"], json!({}));
    fault(&root, "* cut\n");
    common::eventually("box's link down", || link(&root, "box")["state"] != "up");
    let started = shed_server::clock::now();
    let out = shed_on(&root, &["--on", "box", "machine", "stats"])
        .output()
        .expect("shed runs");
    let took = started.elapsed();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("NO_LINK: box: link reconnecting since"),
        "{stderr}"
    );
    assert!(
        took < shed_server::clock::PATIENCE,
        "answered after {took:?}"
    );
    assert!(
        !root.join("local/seen").exists(),
        "no second up-or-down record"
    );
}
