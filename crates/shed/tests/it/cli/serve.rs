use std::io::{BufRead as _, BufReader};
use std::process::Stdio;

use shed_cli::LONG_VERSION;

use super::{SHED, shed_in, stdout};
use crate::common::{eventually, temp_dir};
use crate::detached::Detached;
use crate::spawn::Program;

#[test]
fn run_autostart_starts_a_detached_server() {
    let dir = temp_dir("autostart");
    let guard = Detached::guard(&dir);
    let d = dir.to_str().expect("utf-8 dir");
    let out = shed_in(
        &dir,
        &[
            "run",
            "--autostart",
            "--cwd",
            d,
            "--",
            "sh",
            "-c",
            "echo $PPID; exec sleep 100",
        ],
    );
    assert_eq!(stdout(&out), "t1\n");
    let socket = dir.join("shed.sock");
    let started = format!("server {LONG_VERSION} on {} started", socket.display());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&started),
        "{out:?}"
    );
    let mut server = String::new();
    eventually("the server's pid", || {
        server = stdout(&shed_in(&dir, &["read", "t1"])).trim().to_owned();
        !server.is_empty()
    });
    let again = shed_in(&dir, &["serve", "--detach"]);
    assert!(!again.status.success(), "a second server is refused");
    drop(guard);
    eventually("the server to exit", || {
        !Program::new("kill")
            .args(["-0", &server])
            .stderr(Stdio::null())
            .status()
            .expect("kill -0")
            .success()
    });
}

struct Reap(std::process::Child);
impl Drop for Reap {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

#[test]
fn serve_prints_one_ready_line_once_its_socket_accepts() {
    let dir = temp_dir("ready");
    let serve = Program::new(SHED)
        .arg("--dir")
        .arg(&dir)
        .arg("serve")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("shed serve");
    let mut serve = Reap(serve);
    let mut lines = BufReader::new(serve.0.stdout.take().expect("stdout")).lines();
    let line = lines.next().expect("a line").expect("utf-8");
    let socket = dir.join("shed.sock");
    assert_eq!(
        line,
        format!("shed ready {LONG_VERSION} {}", socket.display())
    );
    assert!(std::os::unix::net::UnixStream::connect(&socket).is_ok());
    serve.0.kill().expect("kill");
    assert!(lines.next().is_none(), "exactly one line");
    serve.0.wait().ok();
}

#[test]
fn a_server_that_exits_before_it_is_ready_is_reported_as_an_exit() {
    let dir = temp_dir("early-exit");
    let _guard = Detached::guard(&dir);
    std::fs::write(dir.join("state.json"), "not json").expect("state");
    let out = shed_in(&dir, &["serve", "--detach"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("shed serve exited (exit status: 1) before it was ready"),
        "{err}"
    );
}

#[test]
fn a_detached_serve_with_its_sample_is_stopped_by_its_guard() {
    let dir = temp_dir("detach-sample");
    let guard = Detached::guard(&dir);
    let out = shed_in(&dir, &["serve", "--detach"]);
    assert!(out.status.success(), "{out:?}");
    let servers = guard.pids();
    assert_eq!(servers.len(), 1, "{servers:?}");
    drop(guard);
    let after = Detached::guard(&dir);
    eventually("the server to exit", || after.pids().is_empty());
    assert!(std::os::unix::net::UnixStream::connect(dir.join("shed.sock")).is_err());
}

#[test]
fn a_test_temp_dir_is_removed_when_its_test_ends_pass_or_fail() {
    let passed = std::thread::spawn(|| temp_dir("ends-pass"))
        .join()
        .expect("passes");
    let (tx, rx) = std::sync::mpsc::channel();
    let failed = std::thread::spawn(move || {
        tx.send(temp_dir("ends-fail")).expect("send");
        panic!("a failing test");
    });
    assert!(failed.join().is_err());
    let failed = rx.recv().expect("the failed test's dir");
    assert!(!passed.exists(), "{}", passed.display());
    assert!(!failed.exists(), "{}", failed.display());
}

#[test]
fn bug_843_detached_server_exits_when_a_test_unwinds_before_shutdown() {
    let dir = temp_dir("autostart-early");
    let socket = dir.join("shed.sock");
    let mut pid = String::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = Detached::guard(&dir);
        let out = shed_in(
            &dir,
            &[
                "run",
                "--autostart",
                "--cwd",
                dir.to_str().expect("dir"),
                "--",
                "sh",
                "-c",
                "echo $PPID; exec sleep 100",
            ],
        );
        assert!(out.status.success(), "{out:?}");
        eventually("the test server", || {
            pid = stdout(&shed_in(&dir, &["read", "t1"])).trim().to_owned();
            !pid.is_empty()
        });
        panic!("test fails before the ordinary shutdown");
    }));
    assert!(result.is_err());
    assert!(pid.parse::<u32>().is_ok_and(|n| n > 1));
    assert!(
        !Program::new("kill")
            .args(["-0", &pid])
            .stderr(Stdio::null())
            .status()
            .expect("query")
            .success()
    );
    assert!(std::os::unix::net::UnixStream::connect(socket).is_err());
}

#[test]
fn a_guard_leaves_a_server_in_a_similarly_named_dir_alone() {
    let root = temp_dir("near");
    let mine = root.join("d");
    let near = root.join("d x");
    std::fs::create_dir_all(&mine).expect("mine");
    std::fs::create_dir_all(&near).expect("near");
    let theirs = Detached::guard(&near);
    let out = shed_in(&near, &["serve", "--detach"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(theirs.pids().len(), 1, "{:?}", theirs.pids());
    let guard = Detached::guard(&mine);
    assert!(guard.pids().is_empty(), "{:?}", guard.pids());
    drop(guard);
    assert!(std::os::unix::net::UnixStream::connect(near.join("shed.sock")).is_ok());
}

#[test]
fn a_guard_stops_a_detached_server_whose_dir_has_spaces() {
    let dir = temp_dir("spaces").join("a b  c");
    std::fs::create_dir_all(&dir).expect("dir");
    let guard = Detached::guard(&dir);
    let out = shed_in(&dir, &["serve", "--detach"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(guard.pids().len(), 1, "{:?}", guard.pids());
    drop(guard);
    let after = Detached::guard(&dir);
    eventually("the server to exit", || after.pids().is_empty());
    assert!(std::os::unix::net::UnixStream::connect(dir.join("shed.sock")).is_err());
}

#[test]
fn a_guard_leaves_a_process_that_only_opens_the_lock_alone() {
    let dir = temp_dir("lock-reader");
    let lock = dir.join("state.lock");
    let writer = std::fs::File::options()
        .create(true)
        .append(true)
        .open(&lock)
        .expect("lock for writing");
    let mut reader = Reap(
        Program::new("sleep")
            .arg("100")
            .stdin(std::fs::File::open(&lock).expect("lock for reading"))
            .stdout(writer)
            .spawn()
            .expect("sleep"),
    );
    let guard = Detached::guard(&dir);
    assert!(guard.pids().is_empty(), "{:?}", guard.pids());
    drop(guard);
    assert!(
        reader.0.try_wait().expect("try_wait").is_none(),
        "the guard killed a process that only opened the lock"
    );
}

#[test]
fn a_guard_leaves_another_server_writing_to_its_lock_alone() {
    let root = temp_dir("lock-writer");
    let dir = root.join("mine");
    let other = root.join("other");
    std::fs::create_dir_all(&dir).expect("mine");
    std::fs::create_dir_all(&other).expect("other");
    let guard = Detached::guard(&dir);
    let out = shed_in(&dir, &["serve", "--detach"]);
    assert!(out.status.success(), "{out:?}");
    let mine = guard.pids();
    assert_eq!(mine.len(), 1, "{mine:?}");
    let writer = std::fs::File::options()
        .append(true)
        .open(dir.join("state.lock"))
        .expect("lock for writing");
    let mut theirs = Reap(
        Program::new(SHED)
            .arg("--dir")
            .arg(&other)
            .arg("serve")
            .stdout(Stdio::piped())
            .stderr(writer)
            .spawn()
            .expect("shed serve"),
    );
    let mut ready = String::new();
    let mut lines = BufReader::new(theirs.0.stdout.take().expect("stdout"));
    lines.read_line(&mut ready).expect("ready line");
    assert!(ready.starts_with("shed ready "), "{ready:?}");
    assert_eq!(guard.pids(), mine);
    drop(guard);
    let after = Detached::guard(&dir);
    eventually("my server to exit", || after.pids().is_empty());
    assert!(theirs.0.try_wait().expect("try_wait").is_none());
    assert!(std::os::unix::net::UnixStream::connect(other.join("shed.sock")).is_ok());
}
