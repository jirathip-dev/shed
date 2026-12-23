use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use shed_server::clock;

use crate::common::{Server, temp_dir};
use crate::{SHED, fault, link, linked, machine, ok, script, shed_on, up};

const CALL_BOUND: Duration = Duration::from_secs(10);
const SILENT: Duration = Duration::from_secs(35);
const REDIAL: Duration = Duration::from_secs(30);

fn within(bound: Duration, root: &Path, args: &[&str]) -> (Output, Duration) {
    let started = clock::now();
    let mut child = shed_on(root, args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("shed runs");
    while child.try_wait().expect("try_wait").is_none() {
        if started.elapsed() > bound {
            child.kill().ok();
            child.wait().ok();
            panic!("shed {args:?} still blocked after {bound:?}");
        }
        clock::sleep(Duration::from_millis(20));
    }
    let took = started.elapsed();
    (child.wait_with_output().expect("shed ends"), took)
}

fn until(what: &str, bound: Duration, mut check: impl FnMut() -> bool) -> Duration {
    let started = clock::now();
    while !check() {
        assert!(started.elapsed() < bound, "no {what} within {bound:?}");
        clock::sleep(Duration::from_millis(50));
    }
    started.elapsed()
}

fn shed_at(root: &Path, target: &str, dir: &str) {
    let dir = root.join(dir);
    let exec = format!("exec '{SHED}' --dir '{}' \"$@\"\n", dir.display());
    script(&root.join(format!("{target}/shed")), &exec);
}

fn two(root: &Path) -> [Server; 2] {
    let (remote, local) = linked(root);
    shed_at(root, "b2.example", "remote");
    ok(root, &["machine", "add", "b2", "b2.example"]);
    until("b2's link", CALL_BOUND, || up(root, "b2"));
    let cwd = root.join("remote");
    let cwd = cwd.to_str().expect("utf-8 dir");
    let run = ["--on", "b2", "run", "--name", "t1", "--cwd", cwd];
    ok(root, &[&run[..], &["--", "sleep", "100"]].concat());
    [local, remote]
}

fn flow(root: &Path, machine: &str) -> String {
    let link = link(root, machine);
    link["flow"]["state"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn refused(out: &Output, code: &str) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{out:?}");
    assert!(stderr.contains(code), "{stderr}");
}

#[test]
fn bug_308_a_hung_link_never_blocks_a_call_to_another_machine_and_comes_back_when_it_clears() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-308.toml"
    ))
    .expect("seed");
    let secs = |key: &str| {
        let secs = seed[key].as_integer().and_then(|s| u64::try_from(s).ok());
        Duration::from_secs(secs.expect("seconds"))
    };
    let root = temp_dir("fault-hang");
    let _servers = two(&root);
    let hang = seed["fault"].as_str().expect("a fault");
    fault(&root, &format!("{hang}\n"));
    let bound = secs("call_secs");
    let (out, took) = within(bound, &root, &["--on", "b2", "ls"]);
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(listed.contains("t1"), "{listed} after {took:?}");
    let (out, _) = within(bound, &root, &["ls"]);
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(
        listed.contains("b2/t1") && !listed.contains("box/t1"),
        "{listed}"
    );
    until("box silent, then cut", secs("silent_secs"), || {
        !up(&root, "box")
    });
    assert_eq!(flow(&root, "b2"), "up", "the other link stays up");
    fault(&root, "");
    until("box back up", REDIAL, || up(&root, "box"));
}

#[test]
fn a_late_call_fails_alone_at_its_deadline_the_link_is_slow_and_the_next_call_never_waits_behind_it()
 {
    let root = temp_dir("fault-one-fact");
    let _servers = two(&root);
    fault(&root, "user@box.example hang\n");
    let bound = CALL_BOUND + Duration::from_secs(3);
    let (out, took) = within(bound, &root, &["get", "box/t1"]);
    refused(&out, "NO_LINK: box: no answer in 10 s");
    assert!(
        took >= CALL_BOUND,
        "failed after {took:?}, before its deadline"
    );
    let slow = link(&root, "box");
    assert_eq!(
        (&slow["flow"]["state"], &slow["flow"]["row"]),
        (&serde_json::json!("slow"), &serde_json::json!("L11")),
        "{slow}"
    );
    assert_eq!(slow["error"], "a call got no answer in 10 s", "{slow}");
    let (out, _) = within(Duration::from_secs(2), &root, &["get", "box/t1"]);
    refused(&out, "NO_LINK: box");
    until("box hung, then cut", SILENT, || !up(&root, "box"));
    assert_eq!(flow(&root, "b2"), "up");
    fault(&root, "");
    until("box back up", REDIAL, || up(&root, "box"));
}

#[test]
fn latency_slows_every_call_and_never_drops_the_link() {
    let root = temp_dir("fault-latency");
    let _servers = two(&root);
    fault(&root, "user@box.example latency 300\n");
    let (out, took) = within(Duration::from_secs(5), &root, &["--on", "box", "ls"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("t1"));
    assert!(
        took >= Duration::from_millis(300),
        "{took:?}: the latency never applied"
    );
    assert!(up(&root, "box"));
}

#[test]
fn packet_loss_delays_calls_and_every_one_answers() {
    let root = temp_dir("fault-loss");
    let _servers = two(&root);
    fault(&root, "user@box.example loss 50\n");
    for _ in 0..10 {
        let (out, _) = within(Duration::from_secs(5), &root, &["--on", "box", "ls"]);
        assert!(String::from_utf8_lossy(&out.stdout).contains("t1"));
    }
    assert!(up(&root, "box"));
}

#[test]
fn a_stall_shorter_than_the_bound_is_waited_out_on_the_same_link() {
    let root = temp_dir("fault-stall");
    let _servers = two(&root);
    let ssh = crate::box_ssh(&root);
    fault(&root, "user@box.example stall 3\n");
    let (out, took) = within(CALL_BOUND, &root, &["--on", "box", "ls"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("t1"));
    assert!(
        took >= Duration::from_secs(2),
        "{took:?}: the stall never applied"
    );
    assert!(up(&root, "box"));
    assert_eq!(crate::box_ssh(&root), ssh, "no reconnect for a stall");
}

#[test]
fn a_cut_link_fails_calls_at_once_and_reconnects_when_the_host_answers() {
    let root = temp_dir("fault-cut");
    let _servers = two(&root);
    fault(&root, "user@box.example cut\n");
    until("box marked not up", Duration::from_secs(3), || {
        !up(&root, "box")
    });
    let (out, _) = within(Duration::from_secs(2), &root, &["get", "box/t1"]);
    refused(&out, "NO_LINK: box: link reconnecting since");
    fault(&root, "");
    until("box back up", REDIAL, || up(&root, "box"));
    assert_eq!(link(&root, "box")["flow"]["row"], "L4");
}

#[test]
fn bug_487_a_dial_that_fails_shows_ssh_last_stderr_line_while_reconnecting() {
    let seed: toml::Table = toml::from_str(include_str!(
        "../../../shed-server/tests/seeds/bug-487.toml"
    ))
    .expect("seed");
    let text = |key: &str| seed[key].as_str().expect("text");
    let root = temp_dir("fault-said");
    let _servers = linked(&root);
    script(
        &root.join("user@box.example/shed"),
        &format!("echo '{}' >&2\nexit 127\n", text("stderr")),
    );
    fault(&root, "user@box.example cut\n");
    until("box marked not up", Duration::from_secs(3), || {
        !up(&root, "box")
    });
    fault(&root, "");
    until("ssh's line as the error", REDIAL, || {
        link(&root, "box")["error"] == text("error")
    });
    assert_eq!(link(&root, "box")["flow"]["state"], "reconnecting");
}

#[test]
fn a_host_gone_mid_run_is_noticed_in_bound_and_rejoins_when_back() {
    let root = temp_dir("fault-gone");
    let _servers = two(&root);
    fault(&root, "user@box.example gone 1\n");
    let bound = CALL_BOUND + Duration::from_secs(3);
    let (out, _) = within(bound, &root, &["ls"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("b2/t1"));
    until("box marked not up", SILENT, || !up(&root, "box"));
    let (out, _) = within(Duration::from_secs(2), &root, &["get", "box/t1"]);
    refused(&out, "NO_LINK: box");
    fault(&root, "");
    until("box back up", REDIAL, || up(&root, "box"));
}

#[test]
fn an_address_change_moves_the_link_to_the_new_address() {
    let root = temp_dir("fault-moved");
    let _servers = two(&root);
    let _moved = Server::start(&root.join("moved"));
    shed_at(&root, "new.example", "moved");
    let there = root.join("moved");
    let there = there.to_str().expect("utf-8 dir");
    let run = [
        "run",
        "--name",
        "moved-here",
        "--cwd",
        there,
        "--",
        "sleep",
        "100",
    ];
    let out = std::process::Command::new(SHED)
        .arg("--dir")
        .arg(there)
        .args(run)
        .output();
    assert!(out.expect("shed runs").status.success());
    fault(&root, "user@box.example moved new.example\n");
    let bound = CALL_BOUND + Duration::from_secs(3);
    let (out, _) = within(bound, &root, &["get", "box/t1"]);
    refused(&out, "NO_LINK: box");
    until("the link at the new address", REDIAL, || {
        up(&root, "box") && ok(&root, &["--on", "box", "ls"]).contains("moved-here")
    });
}

#[test]
fn a_changed_host_key_keeps_the_link_down_until_it_is_fixed() {
    let root = temp_dir("fault-rekey");
    let _servers = two(&root);
    fault(&root, "user@box.example cut\n");
    until("box marked not up", Duration::from_secs(3), || {
        !up(&root, "box")
    });
    fault(&root, "user@box.example rekey\n");
    let ssh = crate::box_ssh(&root);
    until("a refused reconnect", REDIAL, || {
        crate::box_ssh(&root) > ssh
    });
    assert!(!up(&root, "box"), "{}", link(&root, "box"));
    let (out, _) = within(Duration::from_secs(2), &root, &["get", "box/t1"]);
    refused(&out, "NO_LINK: box");
    fault(&root, "");
    until("box back up", REDIAL, || up(&root, "box"));
}

#[test]
fn a_finished_terminal_is_not_ambiguous_its_name_runs_again() {
    let root = temp_dir("symptom-finished");
    let _servers = two(&root);
    let cwd = root.join("remote");
    let cwd = cwd.to_str().expect("utf-8 dir");
    let run = ["--on", "b2", "run", "--name", "t1", "--cwd", cwd];
    let (out, _) = within(CALL_BOUND, &root, &[&run[..], &["--", "true"]].concat());
    refused(&out, "NAME_TAKEN: t1 is running");
    ok(&root, &["send", "b2/t1", "x"]);
    ok(&root, &["kill", "b2/t1"]);
    let (out, _) = within(
        CALL_BOUND,
        &root,
        &[&run[..], &["--replace", "--", "true"]].concat(),
    );
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn the_machine_list_is_reconciled_with_the_config_file() {
    let root = temp_dir("symptom-machines");
    let _servers = two(&root);
    let config = shed_server::Paths::in_dir(&root.join("local")).config;
    let text = std::fs::read_to_string(&config).expect("the config");
    std::fs::write(
        &config,
        text.replace("b2 = \"b2.example\"\n", "b3 = \"b2.example\"\n"),
    )
    .expect("the config, by another writer");
    until("b3 up from the file", CALL_BOUND, || {
        machine(&root, "b3")["flow"]["state"] == "up"
    });
    let (out, _) = within(CALL_BOUND, &root, &["get", "b3/t1"]);
    assert!(out.status.success(), "{out:?}");
    let (out, _) = within(CALL_BOUND, &root, &["get", "b2/t1"]);
    refused(&out, "NO_LINK: b2");
    let (b2, b3) = (machine(&root, "b2"), machine(&root, "b3"));
    assert_eq!(
        (&b2["flow"]["state"], &b2["flow"]["row"], &b2["by"]),
        (&"removed".into(), &"M9".into(), &"file".into()),
        "{b2}"
    );
    assert!(b2.get("link").is_none(), "{b2}");
    assert_eq!(
        (&b3["flow"]["state"], &b3["by"]),
        (&"up".into(), &"file".into()),
        "{b3}"
    );
}
