use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Output;

use shed_server::clock;
use shed_server::proto::BUILD;

use super::{VERSION, script};
use crate::SHED;
use crate::common::{Server, Shed, eventually, path_from, temp_dir};

const FAKE_LINK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/fake-link.py");

fn fake_ssh(root: &Path) -> PathBuf {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::copy(FAKE_LINK, bin.join("ssh")).expect("the fake link");
    let remote = root.join("remote");
    script(
        &root.join("user@box.example/shed"),
        &format!("exec '{SHED}' --dir '{}' \"$@\"\n", remote.display()),
    );
    let says = format!("read -r line\nprintf '%s\\n' '{}'\n", super::refusal());
    script(&root.join("old.example/shed"), &says);
    bin
}

fn shed_on(root: &Path, args: &[&str]) -> Shed {
    let mut cmd = Shed::new(SHED);
    cmd.arg("--dir")
        .arg(root.join("local"))
        .args(args)
        .env("PATH", path_from(&[&root.join("bin")]));
    cmd
}

fn record(root: &Path, text: &mut String, args: &[&str]) -> Output {
    let out = shed_on(root, args).output().expect("shed runs");
    write!(
        text,
        "$ shed {}\n{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout)
    )
    .ok();
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        write!(
            text,
            "[exit {code}] {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .ok();
    }
    out
}

#[test]
fn on_a_machine_run_read_kill_and_ls_reach_the_remote_server_and_versions_must_match() {
    let root = temp_dir("machines");
    let bin = fake_ssh(&root);
    let remote = root.join("remote");
    let _server = Server::start(&remote);
    let path = path_from(&[&bin]);
    let path = path.to_str().expect("utf-8 PATH");
    let local = Server::with_env(&root.join("local"), "3600", &[("PATH", path)]);
    let up = || {
        let ls = shed_on(&root, &["--json", "machine", "ls"]);
        let state = &super::listed(ls, "box")["link"]["flow"]["state"];
        state == "up" || state == "slow"
    };
    let linked = || {
        let retried = 3 * clock::PATIENCE;
        assert!(clock::poll(retried, up), "no link to box in {retried:?}");
    };
    let remote_arg = remote.to_str().expect("utf-8 dir");
    let mut text = String::new();
    for args in [
        &["machine", "ls"][..],
        &["machine", "add", "box", "user@box.example"],
        &["machine", "add", "old", "old.example"],
        &["machine", "add", "bad", "--", "-oProxyCommand=x"],
        &["--on", "nope", "ls"],
        &["--on", "box", "serve"],
        &["--on", "box", "run", "--", "true"],
        &[
            "--on",
            "box",
            "run",
            "--name",
            "t1",
            "--cwd",
            remote_arg,
            "--",
            "sh",
            "-c",
            "echo hello from box; exec sleep 100",
        ],
        &["--on", "box", "wait", "t1", "--output", "hello from box"],
        &["--on", "box", "read", "t1"],
        &["--on", "box", "kill", "t1"],
        &["--on", "box", "ls"],
        &["--on", "old", "ls"],
        &["machine", "rm", "old"],
        &["machine", "rm", "old"],
    ] {
        if args.starts_with(&["--on", "box"]) {
            linked();
        }
        record(&root, &mut text, args);
    }
    let direct = crate::common::Shed::new(crate::SHED)
        .arg("--dir")
        .arg(&remote)
        .arg("ls")
        .output()
        .expect("shed ls");
    assert!(String::from_utf8_lossy(&direct.stdout).contains("t1"));
    let flows = |name: &str| {
        let m = super::listed(shed_on(&root, &["--json", "machine", "ls"]), name);
        (
            m["flow"]["state"].clone(),
            m["by"].clone(),
            m["link"].is_object(),
        )
    };
    eventually("box's machine flow up", || flows("box").0 == "up");
    assert_eq!(flows("box"), ("up".into(), "unknown".into(), true));
    assert_eq!(flows("old"), ("removed".into(), "unknown".into(), false));
    let log = std::fs::read_to_string(bin.join("ssh.log")).expect("ssh ran");
    for option in [
        "-o BatchMode=yes",
        "-o ConnectTimeout=10",
        "-o ControlMaster=auto",
        "-- user@box.example s=$(command -v shed) || s=\"$HOME/.local/bin/shed\";",
    ] {
        assert!(log.contains(option), "{option} missing from {log}");
    }
    drop(local);
    let alone = shed_on(&root, &["--on", "box", "ls"]).output();
    let alone = String::from_utf8(alone.expect("shed runs").stdout).expect("utf-8");
    assert!(alone.contains("\nt1 "), "with no server here: {alone}");
    let local = Server::with_env(&root.join("local"), "3600", &[("PATH", path)]);
    linked();
    std::fs::write(bin.join("faults"), "* cut\n").expect("write the faults");
    eventually("box's link cut", || !up());
    drop(local);
    let text = text
        .replace(root.to_str().expect("utf-8 dir"), "$DIR")
        .replace(VERSION, "$VERSION")
        .replace(BUILD, "$BUILD");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/machines.txt");
    if std::env::var_os("SHED_BLESS").is_some() {
        std::fs::write(&path, &text).expect("write golden");
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(have, text, "machines.txt differs; SHED_BLESS=1 to update");
}
