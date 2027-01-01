use std::path::Path;
use std::process::Output;

use super::{ctl_log, shed, shed_with, text, uid};
use crate::common::{self, temp_dir};
use crate::spawn::Program;

fn autostart(home: &Path) -> Output {
    let guard = crate::detached::Detached::guard(home);
    let out = shed(
        home,
        &[
            "run",
            "--autostart",
            "--",
            "sh",
            "-c",
            "echo $PPID; exec sleep 100",
        ],
    );
    assert!(out.status.success(), "{out:?}");
    let mut server = String::new();
    common::eventually("the server's pid", || {
        server = String::from_utf8_lossy(&shed(home, &["read", "t1"]).stdout)
            .trim()
            .to_owned();
        !server.is_empty()
    });
    drop(guard);
    common::eventually("the server to exit", || {
        !Program::new("kill")
            .args(["-0", &server])
            .stderr(std::process::Stdio::null())
            .status()
            .expect("kill -0")
            .success()
    });
    out
}

#[test]
fn autostart_starts_the_installed_job_and_no_server_of_its_own() {
    let home = temp_dir("aj");
    assert!(shed(&home, &["install"]).status.success());
    std::fs::remove_file(home.join("fake-bin/ctl.log")).expect("clear the log");
    let out = autostart(&home);
    assert!(out.status.success(), "{out:?}");
    assert!(!text(&out).contains("started"), "{out:?}");
    let kick = if cfg!(target_os = "macos") {
        format!("launchctl kickstart gui/{}/dev.shed.serve\n", uid())
    } else {
        "systemctl --user start dev.shed.serve.service\n".to_owned()
    };
    assert!(ctl_log(&home).contains(&kick), "{}", ctl_log(&home));
}

#[test]
fn autostart_without_a_job_starts_a_detached_server() {
    let home = temp_dir("an");
    let out = autostart(&home);
    assert!(out.status.success(), "{out:?}");
    assert!(text(&out).contains("started"), "{out:?}");
    assert_eq!(ctl_log(&home), "", "no job to start");
}

fn a_failed_run_s_server_is_stopped_by_its_guard(home: &Path) {
    let guard = crate::detached::Detached::guard(home);
    let out = shed_with(
        home,
        &["run", "--autostart", "--", "sleep", "100"],
        &[("SHED", "no-such-parent")],
    );
    assert!(!out.status.success(), "{out:?}");
    assert!(text(&out).contains("started"), "{out:?}");
    let servers = guard.pids();
    assert_eq!(servers.len(), 1, "{servers:?}");
    drop(guard);
    let after = crate::detached::Detached::guard(home);
    common::eventually("the server to exit", || after.pids().is_empty());
}

#[test]
fn a_detached_server_is_stopped_when_the_run_that_started_it_fails() {
    a_failed_run_s_server_is_stopped_by_its_guard(&temp_dir("af"));
}

#[test]
fn a_detached_server_in_a_home_with_spaces_is_stopped_by_its_guard() {
    a_failed_run_s_server_is_stopped_by_its_guard(&temp_dir("a b"));
}
