use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Output, Stdio};

use shed_host::Paths;

use super::{SHED, alive, ok};
use crate::common::{Process, eventually, temp_dir};
use crate::detached::Detached;
use crate::spawn::Program;
use shed_host::clock;

#[test]
fn bug_116_a_second_server_is_refused_and_a_dead_ones_lock_is_taken_over() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../../shed-server/tests/seeds/bug-116.toml"
    ))
    .expect("seed");
    let dir = temp_dir("rel-lock");
    let paths = Paths::in_dir(&dir);
    let first = Process::start(&dir);
    std::fs::remove_file(&paths.socket).expect("remove the socket");
    let mut second = Program::new(SHED)
        .arg("--dir")
        .arg(&dir)
        .args(["serve", "--sample", "3600"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("shed serve");
    let mut status = None;
    let exited = || {
        status = second.try_wait().expect("try_wait");
        status.is_some()
    };
    if !clock::poll(clock::PATIENCE, exited) {
        second.kill().ok();
        second.wait().ok();
        panic!("a second server came up beside the first");
    }
    let status = status.expect("exited");
    assert!(!status.success());
    let out = second.wait_with_output().expect("stderr");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(seed["refusal"].as_str().expect("text")),
        "{out:?}"
    );

    drop(first);
    assert!(dir.join("state.lock").exists(), "the dead server's lock");
    let _third = Process::start(&dir);
    assert!(UnixStream::connect(&paths.socket).is_ok());
}

fn autostart(dir: &Path, name: &str) -> Child {
    let d = dir.to_str().expect("utf-8 dir");
    Program::new(SHED)
        .arg("--dir")
        .arg(dir)
        .env_remove("SHED")
        .args(["run", "--autostart", "--name", name, "--cwd", d, "--"])
        .args(["sh", "-c", "echo $PPID; exec sleep 100"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("shed run")
}

struct Launchers(Vec<Child>);

impl Drop for Launchers {
    fn drop(&mut self) {
        for child in &mut self.0 {
            child.wait().ok();
        }
    }
}

#[test]
fn two_autostarts_at_once_share_one_server() {
    let dir = temp_dir("rel-autostart");
    let guard = Detached::guard(&dir);
    let mut launchers = Launchers(vec![autostart(&dir, "x")]);
    launchers.0.push(autostart(&dir, "y"));
    let runs: Vec<Output> = (0..2)
        .map(|_| launchers.0.remove(0).wait_with_output().expect("run"))
        .collect();
    for out in &runs {
        assert!(out.status.success(), "{out:?}");
    }
    let mut servers = Vec::new();
    for name in ["x", "y"] {
        let mut server = String::new();
        eventually("the server's pid", || {
            server = ok(&dir, &["read", name]).trim().to_owned();
            !server.is_empty()
        });
        servers.push(server);
    }
    assert_eq!(servers[0], servers[1], "one server");
    drop(guard);
    eventually("the server to exit", || !alive(&servers[0]));
}

#[test]
fn a_failure_right_after_the_first_autostart_leaves_no_server() {
    let dir = temp_dir("rel-autostart-fail");
    let mut launcher = 0;
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = Detached::guard(&dir);
        let launchers = Launchers(vec![autostart(&dir, "x")]);
        launcher = launchers.0[0].id();
        panic!("the second launch fails");
    }));
    assert!(failed.is_err());
    eventually("the launcher to finish", || {
        let out = Program::new("ps")
            .args(["-o", "stat=", "-p", &launcher.to_string()])
            .output()
            .expect("ps");
        let stat = String::from_utf8_lossy(&out.stdout);
        stat.trim().is_empty() || stat.trim_start().starts_with('Z')
    });
    let after = Detached::guard(&dir);
    assert!(after.pids().is_empty(), "{:?}", after.pids());
    assert!(UnixStream::connect(Paths::in_dir(&dir).socket).is_err());
}
