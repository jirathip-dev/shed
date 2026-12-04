#![cfg(test)]

mod bench;
mod cancel;
mod check;
#[path = "../common/mod.rs"]
mod common;
mod guard;
mod skill;

use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::{Hello, Method, Request};

const SHED: &str = env!("CARGO_BIN_EXE_shed");

const GUARD: &str = r#"
import json, os, sys
mode, dir = sys.argv[1], sys.argv[2]
with open(os.path.join(dir, "starts"), "a") as f:
    f.write(f"{os.getpid()}\n")
for line in sys.stdin:
    asked = json.loads(line)
    with open(os.path.join(dir, "asked"), "a") as f:
        f.write(line)
    if mode == "exit":
        sys.exit(3)
    if mode == "hang":
        sys.stdin.read()
    role = (asked.get("caller") or {}).get("role")
    allow = mode == "allow" or (mode == "deny-rev" and role != "rev")
    answer = {"id": asked["id"] + (mode == "wrong-id"), "allow": allow, "reason": "lanes are stopped with drover kill"}
    print(json.dumps(answer), flush=True)
"#;

fn guard(dir: &Path, mode: &str, per: &str) {
    std::fs::write(dir.join("guard.py"), GUARD).unwrap();
    let py = dir.join("guard.py");
    let cmd = json!(["python3", "-u", py, mode, dir]);
    let wait = if mode == "hang" { 1 } else { 30 };
    let config =
        format!("[script]\nguard = {cmd}\nguard_timeout = {wait}\nguard_per = \"{per}\"\n");
    std::fs::write(Paths::in_dir(dir).config, config).unwrap();
}

fn hook(dir: &Path, sh: &str) {
    let cmd = json!(["sh", "-c", sh]);
    let wait = if sh.starts_with("sleep") { 1 } else { 30 };
    let config = format!("[script]\nguard = {cmd}\nguard_timeout = {wait}\nguard_per = \"call\"\n");
    std::fs::write(Paths::in_dir(dir).config, config).unwrap();
}

fn script(dir: &Path, params: &Value) -> Value {
    let mut conn = Conn::connect(&Paths::in_dir(dir).socket).unwrap();
    conn.call(Method::Script, params).unwrap()
}

fn code(dir: &Path, code: &str) -> Value {
    script(dir, &json!({ "code": code }))
}

fn error_code(reply: &Value) -> &str {
    reply["error"]["code"]
        .as_str()
        .unwrap_or_else(|| panic!("no error: {reply}"))
}

fn lines(dir: &Path, name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .status()
        .unwrap()
        .success()
}

fn start(dir: &Path, name: &str) {
    let d = dir.to_str().unwrap();
    let out = Command::new(SHED)
        .args([
            "--dir",
            d,
            "run",
            "--name",
            name,
            "--cwd",
            d,
            "--label",
            "fleet=perf",
        ])
        .args(["--size", "24x80", "--", "sh", "-c"])
        .arg("printf 'line one\\nline two\\nDo you want to proceed?\\n'; exec cat >/dev/null")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn touch(marker: &Path) -> String {
    format!(
        "await shed.exec({{ cmd: [\"touch\", {:?}] }}); return 1;",
        marker.to_str().unwrap()
    )
}

fn raw(dir: &Path, script: &Value) -> UnixStream {
    let mut stream = UnixStream::connect(Paths::in_dir(dir).socket).unwrap();
    let hello = Request::new(
        1,
        Method::Hello,
        serde_json::to_value(Hello::ours()).unwrap(),
    );
    let script = Request::new(2, Method::Script, script.clone());
    for request in [hello, script] {
        let mut line = serde_json::to_vec(&request).unwrap();
        line.push(b'\n');
        stream.write_all(&line).unwrap();
    }
    stream
}

fn shed_ok(dir: &Path, args: &[&str]) {
    let out = Command::new(SHED)
        .arg("--dir")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn cli(dir: &Path, args: &[&str], stdin: &str) -> std::process::Output {
    let mut child = Command::new(SHED)
        .arg("--dir")
        .arg(dir)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn skill(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skill/script/examples");
    path.join(name).to_str().unwrap().to_owned()
}
