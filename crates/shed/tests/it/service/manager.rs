use std::path::{Path, PathBuf};

use super::{command, ctl_log, job_file, shed, shed_with, text};
use crate::common::{Server, temp_dir};
use crate::ctl::{self, TOOLS, before_path};

fn decoy(name: &str) -> PathBuf {
    let bin = temp_dir(name);
    ctl::fake(&bin, "");
    bin
}

#[test]
fn bug_892_a_temp_folder_with_colons_in_its_name_never_reaches_path_s_service_manager() {
    let decoy = decoy("colons-host-tools");
    let home = temp_dir("tm-service::");
    let path = before_path(&[&home.join("fake-bin"), &decoy]);
    let env = [("PATH", path.as_str())];
    for args in [
        &["install"][..],
        &["install", "--force"],
        &["doctor"],
        &["uninstall"],
    ] {
        let before = ctl_log(&home).len();
        let out = shed_with(&home, args, &env);
        assert!(
            out.status.success() || args == ["doctor"],
            "{args:?}: {out:?}"
        );
        assert!(ctl_log(&home).len() > before, "{args:?} ran the fake");
    }
    assert_eq!(ctl::log(&decoy), "", "PATH's tool stays unused");
}

fn refused(home: &Path, decoy: &Path, tools: Option<&str>, args: &[&str]) -> String {
    let mut shed = command(home, args, &[("PATH", &before_path(&[decoy]))]);
    match tools {
        Some(folder) => shed.env(TOOLS, folder),
        None => shed.env_remove(TOOLS),
    };
    let out = shed.output().expect("shed runs");
    let said = text(&out);
    assert!(!out.status.success(), "{tools:?} {args:?}: {said}");
    assert!(said.contains("$SHED_SERVICE_TOOLS"), "{args:?}: {said}");
    assert!(!said.contains("not loaded"), "{args:?}: {said}");
    assert_eq!(ctl::log(decoy), "", "{tools:?} {args:?}");
    said
}

#[test]
fn doctor_that_could_not_ask_the_manager_never_says_to_stop_the_server() {
    let (home, decoy) = (temp_dir("unasked"), decoy("unasked-host-tools"));
    let d = home.to_str().expect("utf-8 dir");
    assert!(shed(&home, &["install"]).status.success());
    let _server = Server::start(&home);
    let args = ["--dir", d, "doctor"];
    let report = text(&shed(&home, &args));
    assert!(
        report.contains("ok    loaded   dev.shed.serve\n"),
        "{report}"
    );
    for tools in [None, Some(""), Some("fake-bin")] {
        let report = refused(&home, &decoy, tools, &args);
        assert!(report.contains("ok    socket   "), "{report}");
        let loaded = report.lines().find(|l| l.starts_with("FAIL  loaded   "));
        let loaded = loaded.expect("a failed loaded row");
        assert!(loaded.contains("$SHED_SERVICE_TOOLS"), "{report}");
        assert!(!report.contains("stop that server"), "{report}");
    }
}

#[test]
fn bug_914_a_test_build_told_of_no_fake_manager_fails_and_writes_no_job() {
    let (home, decoy) = (temp_dir("nt"), decoy("no-tools-host-tools"));
    for tools in [None, Some(""), Some("fake-bin")] {
        for args in [
            &["install"][..],
            &["install", "--force"],
            &["uninstall"],
            &["doctor"],
        ] {
            refused(&home, &decoy, tools, args);
            assert!(!job_file(&home).exists(), "{tools:?} {args:?}");
        }
    }
    assert!(shed(&home, &["install"]).status.success());
    refused(&home, &decoy, None, &["run", "--autostart", "--", "true"]);
    refused(&home, &decoy, None, &["uninstall"]);
    assert!(
        job_file(&home).exists(),
        "a refused uninstall removes nothing"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn doctor_names_a_registered_binary_that_is_not_the_plist_s_and_the_repair() {
    use super::SHED;

    let home = temp_dir("strayed");
    assert!(shed(&home, &["install"]).status.success());
    let doctor = |program: &str| {
        let env = [("CTL_PROGRAM", program)];
        text(&shed_with(&home, &["doctor"], &env))
    };
    let report = doctor("/gone/target/debug/shed");
    for (row, job) in [("loaded  ", "serve"), ("update  ", "update")] {
        let file = home.join(format!("Library/LaunchAgents/dev.shed.{job}.plist"));
        let (file, at) = (file.display(), format!("gui/{}", super::uid()));
        let line = format!(
            "FAIL  {row} dev.shed.{job} runs /gone/target/debug/shed, not {SHED} as in {file}; \
             fix: launchctl bootout {at}/dev.shed.{job} && launchctl bootstrap {at} {file}\n"
        );
        assert!(report.contains(&line), "{line} in {report}");
    }
    let report = doctor(SHED);
    assert!(
        report.contains("ok    loaded   dev.shed.serve\n"),
        "{report}"
    );
    assert!(report.contains("ok    update   "), "{report}");
}
