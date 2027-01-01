use std::io::{BufRead as _, BufReader, Lines, Write as _};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};
use shed_host::proto::{Hello, Method};

use super::{SHED, shed_in};
use crate::common::{Server, eventually, temp_dir};
use crate::spawn::Program;
struct Holder {
    lines: Lines<BufReader<UnixStream>>,
    out: UnixStream,
}

impl Holder {
    fn at(dir: &Path) -> Self {
        let out = UnixStream::connect(dir.join("shed.sock")).expect("socket");
        let lines = BufReader::new(out.try_clone().expect("clone")).lines();
        let mut holder = Self { lines, out };
        holder.ask(
            Method::Hello,
            &serde_json::to_value(Hello::ours()).expect("hello"),
        );
        holder
    }

    fn ask(&mut self, method: Method, params: &Value) -> Value {
        let line = json!({"jsonrpc": "2.0", "id": 1, "method": method.name(), "params": params});
        writeln!(self.out, "{line}").expect("sent");
        let answer = self.lines.next().expect("an answer").expect("read");
        serde_json::from_str(&answer).expect("json")
    }
}

#[test]
fn slot_run_passes_its_commands_stdin_stdout_and_exit_code_through() {
    let dir = temp_dir("slot-run");
    let _server = Server::start(&dir);
    let run = ["slot", "run", "build", "--", "sh", "-c", "cat; exit 7"];
    let input = dir.join("input");
    std::fs::write(&input, "fed through\n").expect("input");
    let stdin = std::fs::File::open(&input).expect("input");
    let mut child = Program::new(SHED);
    child
        .arg("--dir")
        .arg(&dir)
        .args(run)
        .stdin(Stdio::from(stdin));
    let out = child.output().expect("shed runs");
    assert_eq!(out.status.code(), Some(7), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "fed through\n");
    eventually("the slot to end with its command", || {
        let ls = shed_in(&dir, &["--json", "slot", "ls"]);
        let slots: Value = serde_json::from_slice(&ls.stdout).expect("ls json");
        slots["line"] == json!([])
    });
}

#[test]
fn a_late_slot_run_runs_without_a_slot_or_exits_75() {
    let dir = temp_dir("slot-late");
    let _server = Server::start(&dir);
    let mut holder = Holder::at(&dir);
    holder.ask(Method::SlotLimits, &json!({"max": 1}));
    let slot = json!({"kind": "build", "holder": "lane-a", "cmd": "cargo test"});
    let taken = holder.ask(Method::SlotTake, &slot);
    assert_eq!(taken["result"]["admitted"], true, "{taken}");
    let ls = shed_in(&dir, &["slot", "ls"]);
    let table = String::from_utf8_lossy(&ls.stdout);
    assert!(table.starts_with("max 1"), "{table}");
    assert!(table.contains("build  lane-a  running"), "{table}");
    let late = ["slot", "run", "build", "--wait", "0s", "--late"];
    let fail = shed_in(
        &dir,
        &[&late[..], &["fail", "--", "sh", "-c", "exit 0"]].concat(),
    );
    assert_eq!(fail.status.code(), Some(75), "{fail:?}");
    let ran = shed_in(
        &dir,
        &[&late[..], &["run", "--", "sh", "-c", "exit 3"]].concat(),
    );
    assert_eq!(ran.status.code(), Some(3), "{ran:?}");
}
