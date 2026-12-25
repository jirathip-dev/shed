mod accounts;
mod acp;
mod changes;
mod config;
mod connect;
mod doctor;
mod exec;
mod faults;
mod flow;
mod golden;
mod link;
mod mutual;
mod proxy;
mod script;
mod split;
mod ssh;
mod stats;

use std::collections::BTreeMap;
use std::io::BufRead as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::common::{Lab, Server, Shed};
use serde_json::Value;
use shed_host::clock::{self, Hands};
use shed_host::proto::{EventsParams, Hello, Method, PROTOCOL, Response, RpcError};
use shed_host::runner::Stand;

use self::ssh::{Far, Ssh};
use crate::SHED;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const OLD: &str = "56de739";

const START: Duration = Duration::from_millis(500);
const STEP: Duration = Duration::from_millis(20);
const GRACE: Duration = Duration::from_secs(3);
const PACE: u32 = 8;

fn net(root: &Path) -> (Lab, Arc<Ssh>) {
    static NETS: Mutex<BTreeMap<PathBuf, (Lab, Arc<Ssh>)>> = Mutex::new(BTreeMap::new());
    let mut nets = NETS.lock().expect("the nets");
    let new = || {
        let ssh = Arc::<Ssh>::default();
        let runs = Arc::clone(&ssh);
        let stand: Stand = Arc::new(move |run| {
            runs.run(run);
            0
        });
        let programs = vec![("ssh", stand)];
        let hands = Hands::default();
        (Lab { hands, programs }, ssh)
    };
    let (lab, ssh) = nets.entry(root.to_owned()).or_insert_with(new);
    (lab.clone(), Arc::clone(ssh))
}

fn script(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(path, format!("#!/bin/sh\n{body}")).expect("write script");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

fn joins(root: &Path, target: &str, dir: &str) {
    net(root).1.joins(target, Far::Shed(root.join(dir)));
}

fn joins_script(root: &Path, target: &str, body: &str) {
    script(&root.join(target).join("shed"), body);
    net(root).1.joins(target, Far::Script(root.join(target)));
}

fn refusal() -> String {
    let old = Hello {
        build: OLD.into(),
        protocol: PROTOCOL - 1,
        ..Hello::ours()
    };
    let refusal = Response::err(1.into(), RpcError::version(&Hello::ours(), &old));
    serde_json::to_string(&refusal).expect("json")
}

fn fake_hosts(root: &Path) {
    joins(root, "user@box.example", "remote");
    net(root).1.joins("old.example", Far::Says(refusal()));
}

fn fault(root: &Path, faults: &str) {
    let (lab, ssh) = net(root);
    ssh.fault(faults, lab.hands.now());
}

fn server(root: &Path, dir: &str) -> Server {
    let lab = net(root).0;
    Server::of(Path::new(SHED), &root.join(dir), "3600", &[], Some(&lab))
}

fn shed_at(root: &Path, dir: &str, args: &[&str]) -> Shed {
    let mut cmd = Shed::new(SHED);
    cmd.arg("--dir").arg(root.join(dir)).args(args);
    cmd.lab(&net(root).0);
    cmd
}

fn shed_on(root: &Path, args: &[&str]) -> Shed {
    shed_at(root, "local", args)
}

fn until(root: &Path, what: &str, bound: Duration, mut check: impl FnMut() -> bool) -> Duration {
    let hands = net(root).0.hands;
    let started = hands.now();
    let mut soon = START;
    while !clock::poll(soon, &mut check) {
        let left = bound.saturating_sub(hands.now() - started);
        if left <= STEP {
            assert!(clock::poll(GRACE, &mut check), "no {what} within {bound:?}");
            break;
        }
        hands.advance(left.min(Duration::from_secs(1)));
        let asked = clock::now();
        if check() {
            break;
        }
        let paced = asked.elapsed() * PACE;
        soon = paced.clamp(STEP, START);
    }
    hands.now() - started
}

fn eventually(root: &Path, what: &str, check: impl FnMut() -> bool) {
    until(root, what, 5 * clock::PATIENCE, check);
}

fn linked(root: &Path) -> (Server, Server) {
    fake_hosts(root);
    let (remote, local) = (server(root, "remote"), server(root, "local"));
    for (name, target) in [("box", "user@box.example"), ("old", "old.example")] {
        ok(root, &["machine", "add", name, target]);
    }
    eventually(root, "the link to box", || up(root, "box"));
    (remote, local)
}

fn machine(root: &Path, name: &str) -> Value {
    listed(shed_on(root, &["--json", "machine", "ls"]), name)
}

fn listed(mut ls: Shed, name: &str) -> Value {
    let out = ls.output().expect("ls");
    let list: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    let list = list.as_array().expect("a list").iter();
    list.into_iter()
        .find(|m| m["name"] == name)
        .cloned()
        .unwrap_or_default()
}

fn link(root: &Path, name: &str) -> Value {
    machine(root, name)["link"].clone()
}

fn up(root: &Path, machine: &str) -> bool {
    let state = &link(root, machine)["flow"]["state"];
    state == "up" || state == "slow"
}

fn ok(root: &Path, args: &[&str]) -> String {
    let out = shed_on(root, args).output().expect("shed runs");
    assert!(out.status.success(), "shed {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn box_ssh(root: &Path) -> usize {
    let log = net(root).1.log();
    let to_box = |l: &&String| l.contains("user@box.example");
    log.iter().filter(to_box).count()
}

fn local_events(root: &Path, since: u64) -> impl Iterator<Item = Value> {
    let socket = shed_host::Paths::in_dir(&root.join("local")).socket;
    let mut client = shed_client::Conn::connect(&socket).expect("connect");
    let params = EventsParams {
        since: Some(since),
        ..EventsParams::default()
    };
    let _: Value = client.call(Method::Events, &params).expect("events");
    let (reader, _writer) = client.split();
    let timeout = Some(Duration::from_secs(40));
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    reader
        .lines()
        .map(|l| serde_json::from_str(&l.expect("an event line")).expect("event JSON"))
}
