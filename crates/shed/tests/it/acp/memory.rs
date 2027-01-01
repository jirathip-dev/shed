use std::path::Path;

use serde_json::Value;
use shed_core::proctree::{self, ProcessTable as _};

use super::{events_until, ok, row};
use crate::common::{self, Process, temp_dir};
use crate::spawn::Program;

fn start_fake(dir: &Path, name: &str, id: &str) {
    let agent = crate::python_agent();
    let label = format!("run={name}");
    let run = ["run", "--name", name, "--label", &label, "--acp", id, "--"];
    ok(
        dir,
        &[&run[..], &["python3", agent.to_str().expect("utf-8")]].concat(),
    );
    let ready = ["wait", name, "--output", "ACP session ready"];
    ok(dir, &[&ready[..], &["--timeout", "60"]].concat());
}

#[test]
fn top_splits_the_memory_of_a_child_the_agent_started_into_work_and_lists_it_by_name() {
    let dir = temp_dir("acp-top-split");
    let _server = Process::sampling(&dir, "0.2");
    start_fake(&dir, "g", "fake");
    ok(&dir, &["send", "g", "hi"]);
    ok(&dir, &["wait", "g", "--until", "done", "--timeout", "60"]);
    for args in [&["top"][..], &["ls"]] {
        assert!(
            row(&dir, args, "g").contains(&"STATE=done".to_owned()),
            "{args:?}"
        );
    }
    ok(&dir, &["send", "g", "hog"]);
    let mb = |info: &Value, k: &str| info["resources"][k].as_u64().unwrap_or(0);
    common::eventually("the child's memory under work", || {
        let info: Value = serde_json::from_str(&ok(&dir, &["get", "g"])).expect("JSON");
        mb(&info, "work_mb") >= 200
    });
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "g"])).expect("JSON");
    assert!(mb(&info, "agent_mb") < 100, "{info}");
    let top = row(&dir, &["top"], "g");
    let cell = |k: &str| {
        top.iter()
            .find_map(|c| c.strip_prefix(k))
            .unwrap_or_default()
    };
    let agent: u64 = cell("AGENT=").trim_end_matches('M').parse().expect("AGENT");
    let work: u64 = cell("WORK=").trim_end_matches('M').parse().expect("WORK");
    assert!(agent < 100 && work >= 200, "{top:?}");
    let totals = ok(&dir, &["top"]);
    let totals = totals.lines().last().unwrap_or_default();
    assert!(
        totals.starts_with("1 awake, 0 hibernated; agent "),
        "{totals}"
    );

    let short = ok(&dir, &["top", "g"]);
    assert!(short.starts_with("PID"), "{short}");
    let name = short
        .lines()
        .nth(1)
        .and_then(|l| l.split_whitespace().last());
    assert!(
        name.is_some_and(|n| n.to_lowercase().starts_with("python")),
        "{short}"
    );
    assert!(
        !short.contains("example.invalid") && !short.contains("-c"),
        "{short}"
    );
    let full = ok(&dir, &["top", "g", "--full"]);
    assert!(
        full.contains("https://user:secret@example.invalid/"),
        "{full}"
    );
    ok(&dir, &["kill", "g"]);
}

#[test]
fn bug_890_the_memory_child_writes_to_every_page_for_as_long_as_it_holds_them() {
    let agent = crate::python_agent();
    let watched = "import subprocess, sys, time
held, ticks = [], []
subprocess.Popen = lambda argv, **_: held.append(argv[2])
sys.path.insert(0, sys.argv[1])
import fake_acp
fake_acp.hog(1)
class Enough(Exception): pass
def tick(_):
    ticks.append(bytes(child['b'][::4096]))
    if len(ticks) == 3: raise Enough
time.sleep, child = tick, {}
try: exec(held[0], child)
except Enough: pass
idle = [at for a, b in zip(ticks, ticks[1:]) for at in range(len(a)) if a[at] == b[at]]
sys.exit(f'{len(ticks)} ticks of {len(ticks[0])} pages, idle: {idle}' if len(ticks) < 3 or len(ticks[0]) != 256 or idle else 0)";
    let out = Program::new("python3")
        .args(["-B", "-c", watched])
        .arg(agent.parent().expect("a folder"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("python3 runs");
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn a_child_over_the_memory_limit_is_ended_and_the_agent_carries_on() {
    let dir = temp_dir("acp-mem-max");
    let scoped = shed_host::limit::scoped();
    let _server = Process::sampling(&dir, if scoped { "4" } else { "0.2" });
    let agent = crate::python_agent();
    let agent = agent.to_str().expect("utf-8");
    let run = [
        "run",
        "--name",
        "g",
        "--label",
        "run=g",
        "--mem-max",
        "200M",
    ];
    ok(
        &dir,
        &[&run[..], &["--acp", "fake", "--", "python3", agent]].concat(),
    );
    ok(&dir, &["wait", "g", "--output", "ACP session ready"]);
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "g"])).expect("JSON");
    assert_eq!(info["mem_max_mb"], 200, "{info}");
    let listed: Value = serde_json::from_str(&ok(&dir, &["ls", "--json"])).expect("JSON");
    assert_eq!(listed[0]["mem_max_mb"], 200, "{listed}");
    assert!(row(&dir, &["top"], "g").contains(&"LIMIT=200M".to_owned()));
    ok(&dir, &["send", "g", "hog 400"]);
    let limited = events_until(&dir, "g", |e| e["event"] == "mem-limit");
    let event: Value = serde_json::from_str(limited.last().expect("an event")).expect("JSON");
    assert_eq!(event["limit_mb"], 200, "{event}");
    let by = if scoped { "kernel" } else { "shed" };
    assert_eq!(event["ended_by"], by, "{event}");
    let process = event["process"].as_str().unwrap_or_default();
    assert!(process.to_lowercase().contains("python"), "{event}");
    let pid = info["pid"].as_i64().and_then(|p| i32::try_from(p).ok());
    let pid = pid.expect("a pid");
    common::eventually("the child gone", || {
        let procs = proctree::system().list().unwrap_or_default();
        let tree = proctree::tree(&procs, pid, &std::collections::BTreeSet::new());
        tree.iter().all(|p| p.rss_bytes < 300 << 20)
    });
    ok(&dir, &["wait", "g", "--until", "done", "--timeout", "60"]);
    ok(&dir, &["send", "g", "hi"]);
    ok(&dir, &["wait", "g", "--until", "done", "--timeout", "60"]);
    assert_eq!(ok(&dir, &["read", "g", "--lines", "1"]), "you said: hi\n");
    let all = events_until(&dir, "g", |e| e["text"] == "you said: hi");
    let limits = all.iter().filter(|l| l.contains(r#""event":"mem-limit""#));
    assert_eq!(limits.count(), 1, "{all:?}");
    ok(&dir, &["kill", "g"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_limited_terminal_runs_in_its_own_scope_its_children_ranked_first_and_none_outlives_it() {
    if !shed_host::limit::scoped() {
        eprintln!("skipped: no user systemd with the memory controller here");
        return;
    }
    let dir = temp_dir("acp-mem-scope");
    let mut server = Process::sampling(&dir, "0.2");
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let scope = |pid: &Value| {
        let cgroup = read(&format!("/proc/{pid}/cgroup"));
        let path = cgroup.lines().find_map(|l| l.strip_prefix("0::"));
        format!("/sys/fs/cgroup{}", path.unwrap_or_default())
    };
    ok(
        &dir,
        &[
            "run",
            "--name",
            "s",
            "--mem-max",
            "200M",
            "--",
            "sleep",
            "100",
        ],
    );
    let info: Value = serde_json::from_str(&ok(&dir, &["get", "s"])).expect("JSON");
    let ours = scope(&std::process::id().into());
    let mut sleeper = String::new();
    common::eventually("a scope of its own", || {
        sleeper = scope(&info["pid"]);
        let its = std::path::Path::new(&sleeper).extension();
        sleeper != ours && its.is_some_and(|e| e == "scope")
    });
    common::eventually(
        "the scope's limit, which systemd sets once the process is in it",
        || read(&format!("{sleeper}/memory.max")).trim() == "209715200",
    );

    let agent = crate::python_agent();
    let agent = agent.to_str().expect("utf-8");
    let run = [
        "run",
        "--name",
        "g",
        "--label",
        "run=g",
        "--mem-max",
        "200M",
    ];
    ok(
        &dir,
        &[&run[..], &["--acp", "fake", "--", "python3", agent]].concat(),
    );
    ok(&dir, &["wait", "g", "--output", "ACP session ready"]);
    ok(&dir, &["send", "g", "hog 50"]);
    let g: Value = serde_json::from_str(&ok(&dir, &["get", "g"])).expect("JSON");
    let bridge = g["pid"]
        .as_i64()
        .and_then(|p| i32::try_from(p).ok())
        .expect("a pid");
    let adj = |pid: i32| {
        read(&format!("/proc/{pid}/oom_score_adj"))
            .trim()
            .to_owned()
    };
    common::eventually("the child ranked first", || {
        let procs = proctree::system().list().unwrap_or_default();
        let tree = proctree::tree(&procs, bridge, &std::collections::BTreeSet::new());
        let (hog, rest): (Vec<_>, Vec<_>) = tree.iter().partition(|p| p.rss_bytes > 40 << 20);
        hog.iter().all(|p| adj(p.pid) == "1000")
            && !hog.is_empty()
            && rest
                .iter()
                .all(|p| adj(p.pid) == adj(std::process::id().cast_signed()))
    });

    server.0.kill().expect("kill shed serve");
    server.0.wait().expect("reap shed serve");
    let _again = Process::sampling(&dir, "0.2");
    common::eventually("the sleeper's scope gone", || {
        !std::path::Path::new(&sleeper).exists()
    });
    ok(&dir, &["kill", "g"]);
}
