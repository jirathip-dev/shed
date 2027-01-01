use std::io::{BufRead as _, BufReader, Write as _};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Stdio;

use shed_cli::BUILD;

use super::{SHED, VERSION, fault, server, shed_on};
use crate::common::{Server, temp_dir};
use crate::spawn::Program;

#[test]
fn connect_carries_the_protocol_over_a_socketpair() {
    let dir = temp_dir("connect");
    let _server = Server::start(&dir);
    let (ours, theirs) = UnixStream::pair().expect("socketpair");
    let mut child = Program::new(SHED)
        .arg("--dir")
        .arg(&dir)
        .arg("connect")
        .stdin(Stdio::from(OwnedFd::from(
            theirs.try_clone().expect("clone"),
        )))
        .stdout(Stdio::from(OwnedFd::from(theirs)))
        .spawn()
        .expect("shed connect starts");
    let mut reader = BufReader::new(ours.try_clone().expect("clone"));
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/hello.jsonl");
    let golden = std::fs::read_to_string(golden).expect("hello golden");
    let exchange: Vec<String> = golden
        .lines()
        .map(|l| {
            l.replace("$VERSION", VERSION)
                .replace("$BUILD", BUILD)
                .replace("$SHED", env!("CARGO_BIN_EXE_shed"))
        })
        .collect();
    let mut call = |request: &str| {
        (&ours)
            .write_all(format!("{request}\n").as_bytes())
            .expect("write");
        let mut line = String::new();
        reader.read_line(&mut line).expect("read");
        line.trim_end().to_owned()
    };
    assert_eq!(call(&exchange[0]), exchange[1]);
    assert_eq!(
        call(r#"{"jsonrpc":"2.0","id":2,"method":"ls","params":{}}"#),
        r#"{"jsonrpc":"2.0","id":2,"result":[]}"#
    );
    ours.shutdown(std::net::Shutdown::Write).expect("shutdown");
    assert!(child.wait().expect("shed connect ends").success());
}

#[test]
fn on_a_machine_ssh_cannot_reach_fails_fast_with_the_hint() {
    let root = temp_dir("machine-down");
    fault(&root, "* cut\n");
    let _local = server(&root, "local");
    assert!(
        shed_on(&root, &["machine", "add", "down", "down.example"])
            .status()
            .expect("shed runs")
            .success()
    );
    let out = shed_on(&root, &["--on", "down", "ls"]).within(shed_host::clock::PATIENCE);
    let out = out.expect("shed --on ends after ssh exited");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no answer from shed on down")
            && stderr.contains("`ssh down.example shed hello`"),
        "{stderr}"
    );
}
