mod attach;
mod capabilities;
mod effort;
mod fork;
mod golden;
mod hibernate;
mod install;
mod limit;
mod login;
mod mcp;
mod memory;
mod mode;
mod model;
mod model_used;
mod models;
mod output;
mod question;
mod replay;
mod restart;
mod resume;
mod set;
mod steer;
mod tools;
mod turn;
mod usage;
mod warm;

use std::io::BufRead as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::agent::FAKE;
use crate::common::{Server, eventually, ok, shed};
use serde_json::{Value, json};
use shed_client::Conn;
use shed_host::Paths;
use shed_host::clock::Hands;
use shed_host::proto::{EventsParams, Method};

fn sha256(path: &Path) -> String {
    let out = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .or_else(|_| Command::new("sha256sum").arg(path).output())
        .expect("a sha256 tool");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.split_whitespace().next().expect("a sum").to_owned()
}

fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        os => os,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

fn npm_package(dir: &Path, name: &str, manifest: &Value) -> String {
    let pkg = dir.join("npm").join(name).join("package");
    std::fs::create_dir_all(&pkg).expect("npm package dir");
    std::fs::write(pkg.join("package.json"), manifest.to_string()).expect("package.json");
    std::fs::write(pkg.join("bin.js"), "console.log('npx-agent ran')\n").expect("bin.js");
    let tgz = dir.join(format!("{name}.tgz"));
    let tar = Command::new("tar")
        .arg("-czf")
        .arg(&tgz)
        .arg("-C")
        .arg(pkg.parent().expect("parent"))
        .arg("package")
        .status()
        .expect("tar");
    assert!(tar.success());
    tgz.to_str().expect("utf-8").to_owned()
}

fn registry(dir: &Path) -> PathBuf {
    let pkg = dir.join("pkg");
    std::fs::create_dir_all(&pkg).expect("pkg dir");
    let never = "#!/bin/sh\necho 'fake-acp runs on a thread of the test' >&2\nexit 1\n";
    std::fs::write(pkg.join(FAKE), never).expect("the agent's file");
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(pkg.join(FAKE), mode).expect("chmod");
    let archive = dir.join("fake-acp.tar.gz");
    let tar = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&pkg)
        .arg("fake-acp")
        .status()
        .expect("tar");
    assert!(tar.success());
    let url = format!("file://{}", archive.display());
    let binary =
        |sum: &str| json!({platform(): {"archive": url, "cmd": "./fake-acp", "sha256": sum}});
    let sum = sha256(&archive);
    let lister = json!({platform(): {"archive": url, "cmd": "./fake-acp", "sha256": sum,
        "args": ["--sessions"]}});
    let npx = npm_package(
        dir,
        "npx-agent",
        &json!({"name": "npx-agent", "version": "1.2.3", "bin": {"npx-agent": "./bin.js"}}),
    );
    let no_bin = npm_package(
        dir,
        "no-bin",
        &json!({"name": "no-bin", "version": "1.0.0"}),
    );
    let missing = dir.join("missing.tgz");
    let registry = json!({"version": "1.0.0", "agents": [
        {"id": "fake", "version": "0.1.0", "name": "Fake Agent", "icon": "https://example.com/fake.svg",
            "distribution": {"binary": binary(&sum)}},
        {"id": "lister", "version": "0.1.0", "name": "Lister", "icon": "https://example.com/lister.svg",
            "distribution": {"binary": lister}},
        {"id": "npx-agent", "version": "1.2.3", "distribution": {"npx": {
            "package": npx, "args": ["--acp"], "env": {"NO_UPDATE": "1"}}}},
        {"id": "no-bin", "version": "1.0.0", "distribution": {"npx": {"package": no_bin}}},
        {"id": "npx-missing", "version": "1.0.0", "distribution": {"npx": {"package": missing}}},
        {"id": "uvx-agent", "version": "0.4.0", "distribution": {"uvx": {"package": "uvx-agent==0.4.0"}}},
        {"id": "bad-sum", "version": "0.1.0", "distribution": {"binary": binary("00")}},
    ]});
    let path = dir.join("registry.json");
    std::fs::write(&path, registry.to_string()).expect("write the registry");
    path
}

fn events_until(dir: &Path, run: &str, last: impl Fn(&Value) -> bool) -> Vec<String> {
    let mut client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let params = EventsParams {
        labels: [("run".to_owned(), run.to_owned())].into(),
        since: Some(0),
    };
    let _: Value = client.call(Method::Events, &params).expect("events");
    let (reader, _writer) = client.split();
    reader
        .get_ref()
        .set_read_timeout(Some(shed_host::clock::PATIENCE))
        .expect("timeout");
    let deadline = shed_host::clock::now() + Duration::from_mins(2);
    let mut lines = Vec::new();
    for line in reader.lines() {
        assert!(
            shed_host::clock::now() < deadline,
            "no awaited event in 120 s: {lines:?}"
        );
        let line = line.expect("an event line");
        let done = last(&serde_json::from_str(&line).expect("event JSON"));
        lines.push(line);
        if done {
            return lines;
        }
    }
    panic!("the events ended early: {lines:?}");
}

fn is_state(state: &str) -> impl Fn(&Value) -> bool {
    move |e| e["event"] == "state" && e["state"] == state
}

fn start_fake(dir: &Path, name: &str, id: &str) {
    let label = format!("run={name}");
    let run = ["run", "--name", name, "--label", &label, "--acp", id, "--"];
    ok(dir, &[&run[..], &[FAKE]].concat());
    ready(dir, name);
}

pub(crate) fn ready(dir: &Path, name: &str) {
    let ready = ["wait", name, "--output", "ACP session ready"];
    ok(dir, &[&ready[..], &["--timeout", "60"]].concat());
    eventually("the session's id at the server", || {
        let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
        info["session"]["id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    });
}

fn reported(dir: &Path, name: &str) -> Value {
    let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
    info["reported"].clone()
}

fn start_with_history(dir: &Path, name: &str, history: &Path, extra: &[&str]) {
    let label = format!("run={name}");
    let run = ["run", "--name", name, "--label", &label, "--acp", "fake"];
    let cmd = ["--", FAKE, "--history"];
    let history = history.to_str().expect("utf-8");
    ok(dir, &[&run[..], extra, &cmd, &[history]].concat());
}

fn row(dir: &Path, args: &[&str], name: &str) -> Vec<String> {
    let out = ok(dir, args);
    let head = out.lines().next().unwrap_or_default().split_whitespace();
    let line = out.lines().find(|l| l.starts_with(&format!("{name} ")));
    let cells = line.unwrap_or_default().split_whitespace();
    head.zip(cells).map(|(h, c)| format!("{h}={c}")).collect()
}

fn sleepy_server(dir: &Path) -> Server {
    Server::with_env(dir, "3600", &[("SHED_ACP_HIBERNATE_AFTER", "20")])
}

fn until(dir: &Path, name: &str, state: &str) {
    let wait = ["wait", name, "--until", state, "--timeout", "60"];
    assert_eq!(ok(dir, &wait), format!("{name} {state}\n"));
}

pub(crate) fn asleep(clock: &Hands, dir: &Path, name: &str) {
    eventually("the agent to hibernate", || {
        clock.advance(Duration::from_secs(20));
        reported(dir, name)["state"] == "hibernated"
    });
}

fn first_turn(dir: &Path, name: &str) {
    ok(dir, &["send", name, "hi"]);
    until(dir, name, "done");
}

fn stop(server: &mut Server) {
    server.stop();
}
