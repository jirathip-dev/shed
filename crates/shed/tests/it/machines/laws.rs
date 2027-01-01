use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::BufRead as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use serde_json::{Value, json};
use shed_client::proto::{Input, Method, SendParams, frame};
use shed_client::{Calls as _, Conn};

use super::{Server, eventually, fake_hosts, fault, net, server, shed_on, until, up};
use crate::agent::FAKE;
use crate::common::temp_dir;

const RECORD: &str = "id = \"fake\"\nagent = \"fake\"\nconfig_dir_var = \"FAKE_HOME\"\n\
                      status = \"echo in\"\nlimit = [\"hit your limit\"]\nresets = [\"resets \"]\n\
                      session_files = [\"projects/*/{session}.jsonl\"]\n";
const SETTLE: Duration = Duration::from_secs(20);
const ACCOUNTS: [&str; 4] = ["a", "b", "c", "d"];

#[derive(Debug, Clone, Copy)]
enum Op {
    Send { steer: bool, limit: bool },
    Run { far: bool },
    Remove { far: bool },
    Add { blocked: bool },
    Use(usize),
    Check(usize),
    Clock(u64),
    Cut(bool),
    Full(bool),
    Crash,
    Restart,
    CrashFar,
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let send = (any::<bool>(), proptest::bool::weighted(0.4));
    let one = prop_oneof![
        8 => send.prop_map(|(steer, limit)| Op::Send { steer, limit }),
        3 => any::<bool>().prop_map(|far| Op::Run { far }),
        2 => any::<bool>().prop_map(|far| Op::Remove { far }),
        1 => any::<bool>().prop_map(|blocked| Op::Add { blocked }),
        2 => (0..ACCOUNTS.len()).prop_map(Op::Use),
        2 => (0..ACCOUNTS.len()).prop_map(Op::Check),
        2 => (1_u64..4_000).prop_map(Op::Clock),
        3 => any::<bool>().prop_map(Op::Cut),
        3 => any::<bool>().prop_map(Op::Full),
        3 => Just(Op::Crash),
        2 => Just(Op::Restart),
        1 => Just(Op::CrashFar),
    ];
    let limit = Op::Send {
        steer: false,
        limit: true,
    };
    let phrase = (0..4, any::<bool>(), any::<bool>()).prop_map(move |(which, one, two)| {
        let next = Op::Send {
            steer: two,
            limit: false,
        };
        match which {
            0 | 1 => vec![limit, Op::Add { blocked: one }, next],
            2 => vec![Op::Full(one), Op::Run { far: false }, Op::Crash],
            _ => vec![Op::Cut(true), Op::Run { far: one }, next, Op::Cut(false)],
        }
    });
    let part = prop_oneof![1 => one.prop_map(|op| vec![op]), 1 => phrase];
    vec(part, 5..9).prop_map(|parts| parts.concat())
}

#[derive(Default)]
struct Kept {
    there: BTreeSet<String>,
    gone: BTreeSet<String>,
}

struct World {
    root: PathBuf,
    here: Option<Server>,
    far: Option<Server>,
    made: usize,
    kept: [Kept; 2],
    lane: String,
    sent: BTreeMap<String, String>,
    accounts: BTreeMap<String, (u64, u64)>,
    preferred: Option<String>,
    added: usize,
    seq: u64,
    full: bool,
    cut: bool,
}

impl World {
    fn new(root: PathBuf) -> Self {
        fake_hosts(&root);
        let providers = shed_host::Paths::in_dir(&root.join("local")).providers();
        fs::create_dir_all(&providers).expect("providers dir");
        fs::write(providers.join("fake.toml"), RECORD).expect("the record");
        let mut world = Self {
            far: Some(server(&root, "remote")),
            here: Some(server(&root, "local")),
            root,
            made: 0,
            kept: Default::default(),
            lane: String::new(),
            sent: BTreeMap::new(),
            accounts: BTreeMap::new(),
            preferred: None,
            added: 0,
            seq: 0,
            full: false,
            cut: false,
        };
        world.ok(&["machine", "add", "box", "user@box.example"]);
        world.account(false);
        world.ok(&["run", "--name", "mark", "--", "true"]);
        world.kept[0].there.insert("mark".to_owned());
        world.lane();
        world
    }

    fn call(&self, args: &[&str]) -> Result<String, String> {
        let out = shed_on(&self.root, args).output().expect("shed runs");
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        if out.status.success() {
            Ok(text(&out.stdout))
        } else {
            Err(text(&out.stderr))
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        self.call(args).unwrap_or_else(|e| panic!("{args:?}: {e}"))
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(&[&["--json"], args].concat())).expect("JSON")
    }

    fn name(&mut self, kind: &str) -> String {
        self.made += 1;
        format!("{kind}{}", self.made)
    }

    fn account(&mut self, blocked: bool) {
        let Some(name) = ACCOUNTS.get(self.added) else {
            return;
        };
        self.added += 1;
        self.ok(&["account", "add", "fake", name]);
        if blocked {
            let listed = self.json(&["account", "ls", "fake"]);
            let mut listed = listed.as_array().expect("a list").iter();
            let ours = listed.find(|a| a["name"] == *name).expect("listed");
            let folder = Path::new(ours["folder"].as_str().expect("a folder"));
            fs::write(folder.join("projects"), "").expect("block the folder");
        }
        self.ok(&["account", "status", "fake", name]);
    }

    fn lane(&mut self) {
        self.lane = self.name("l");
        let history = self.root.join(&self.lane);
        let history = history.to_str().expect("utf-8");
        let run = ["run", "--name", &self.lane, "--acp", "fake"];
        let account = ["--account", "auto", "--", FAKE, "--unique"];
        let fake = ["--steer", "--history", history];
        if let Err(why) = self.call(&[&run[..], &account, &fake].concat()) {
            self.unsure(0, &self.lane.clone(), &why);
            self.lane.clear();
            return;
        }
        let ready = ["--output", "ACP session ready", "--timeout", "60"];
        self.ok(&[&["wait", &self.lane], &ready[..]].concat());
        self.acked(0, &self.lane.clone(), true);
    }

    fn acked(&mut self, at: usize, name: &str, there: bool) {
        let kept = &mut self.kept[at];
        if there {
            kept.there.insert(name.to_owned());
        } else {
            kept.there.remove(name);
            kept.gone.insert(name.to_owned());
        }
    }

    fn unsure(&mut self, at: usize, name: &str, why: &str) {
        let unsaved = why.contains("not saved");
        assert!(!unsaved || self.full, "{name}: {why}");
        if unsaved {
            self.kept[at].there.remove(name);
        }
    }

    fn full(&mut self, full: bool) {
        let block = self.root.join("local/state.json.tmp");
        if full {
            crate::common::eventually("the blocked write", || {
                fs::remove_file(&block).ok();
                fs::create_dir_all(&block).is_ok()
            });
        } else if self.full {
            fs::remove_dir(&block).expect("free the write");
        }
        self.full = full;
    }

    fn step(&mut self, op: Op) {
        match op {
            Op::Send { steer, limit } if !self.lane.is_empty() => {
                let word = if limit { "limit" } else { "echo" };
                let text = format!("{word} {}.", self.name("m"));
                let params = SendParams {
                    name: self.lane.clone(),
                    text: frame(&Input::Prompt(text.clone())),
                    steer,
                    ..SendParams::default()
                };
                if self.client().send(&params).is_ok() {
                    self.sent.insert(text, params.name);
                }
            }
            Op::Run { far } => {
                let name = self.name("t");
                let at = usize::from(far);
                let cwd = self.root.join("remote");
                let cwd = cwd.to_str().expect("utf-8");
                let on: &[&str] = if far { &["--on", "box"] } else { &[] };
                let run = ["run", "--name", &name, "--cwd", cwd, "--", "true"];
                match self.call(&[on, &run].concat()) {
                    Ok(_) => self.acked(at, &name, true),
                    Err(why) => self.unsure(at, &name, &why),
                }
            }
            Op::Remove { far } => {
                let at = usize::from(far);
                let ours = self.kept[at].there.iter().rfind(|n| n.starts_with('t'));
                let Some(name) = ours.cloned() else { return };
                let on: &[&str] = if far { &["--on", "box"] } else { &[] };
                match self.call(&[on, &["rm", &name]].concat()) {
                    Ok(_) => self.acked(at, &name, false),
                    Err(why) => self.unsure(at, &name, &why),
                }
            }
            Op::Add { blocked } => self.account(blocked),
            Op::Use(which) => {
                let used = self.call(&["account", "use", "fake", ACCOUNTS[which]]);
                if used.map_or_else(|why| why.contains("not saved"), |_| true) {
                    self.preferred = Some(ACCOUNTS[which].to_owned());
                }
            }
            Op::Check(which) => _ = self.call(&["account", "status", "fake", ACCOUNTS[which]]),
            Op::Clock(secs) => net(&self.root).0.hands.jump(Duration::from_secs(secs)),
            Op::Cut(cut) => {
                fault(&self.root, if cut { "* cut\n" } else { "" });
                self.cut = cut;
            }
            Op::Full(full) => self.full(full),
            Op::Crash => {
                drop(self.here.take());
                self.full(false);
                self.here = Some(server(&self.root, "local"));
            }
            Op::Restart => {
                self.full(false);
                self.here.take().expect("it runs").stop();
                self.here = Some(server(&self.root, "local"));
            }
            Op::CrashFar => {
                drop(self.far.take());
                self.far = Some(server(&self.root, "remote"));
            }
            Op::Send { .. } => {}
        }
    }

    fn client(&self) -> Conn {
        let socket = shed_host::Paths::in_dir(&self.root.join("local")).socket;
        Conn::connect(&socket).expect("connect")
    }

    fn events(&self) -> impl Iterator<Item = Value> + use<> {
        let mut client = self.client();
        let since = json!({"since": self.seq});
        let _: Value = client.call(Method::Events, &since).expect("events");
        let (reader, _writer) = client.split();
        let most = Some(Duration::from_secs(5));
        reader.get_ref().set_read_timeout(most).expect("timeout");
        let lines = reader.lines().map(|l| l.expect("the event in time"));
        lines.map(|l| serde_json::from_str(&l).expect("event JSON"))
    }

    fn events_go_on_or_start_over(&mut self) {
        let note = self.name("n");
        let mut client = self.client();
        let label = json!({"name": "mark", "labels": [format!("n={note}")]});
        if let Err(why) = client.call::<_, Value>(Method::LabelSet, &label) {
            let why = why.to_string();
            assert!(self.full && why.contains("not saved"), "{why}");
        }
        let mut next = self.seq + 1;
        for event in self.events() {
            if event["method"] == "reset" {
                assert_eq!(next, self.seq + 1, "a reset comes first");
                next = event["params"]["seq"].as_u64().expect("a seq") + 1;
                continue;
            }
            assert_eq!(event["seq"], next, "none is missing: {event}");
            next += 1;
            if event["event"] == "labels" && event["labels"]["n"] == *note {
                break;
            }
        }
        self.seq = next - 1;
    }

    fn terminals_stay_as_they_were_answered(&self) {
        let listed = self.json(&["ls"]);
        let listed = listed.as_array().expect("a list").iter();
        let names: BTreeSet<&str> = listed.filter_map(|t| t["name"].as_str()).collect();
        let kept = &self.kept[0];
        for name in &kept.there {
            assert!(names.contains(name.as_str()), "{name} is lost: {names:?}");
        }
        for name in &kept.gone {
            assert!(!names.contains(name.as_str()), "{name} came back");
        }
    }

    fn accounts_never_forget(&mut self) {
        let now = shed_host::host::within(None, shed_host::clock::unix_now);
        let hands = net(&self.root).0.hands;
        let now = now
            + hands
                .now()
                .duration_since(shed_host::clock::now())
                .as_secs();
        let listed = self.json(&["account", "ls", "fake"]);
        for account in listed.as_array().expect("a list") {
            let name = account["name"].as_str().expect("a name").to_owned();
            let at = |key: &str| account[key].as_u64().unwrap_or_default();
            let new = (at("checked_at"), at("limited_until"));
            let old = self.accounts.insert(name.clone(), new).unwrap_or_default();
            assert!(new.0 >= old.0, "{name}: an older check: {old:?}, {new:?}");
            assert!(
                new.1 >= old.1 || old.1 <= now + 5,
                "{name}: a limit is gone before its end: {old:?}, {new:?}"
            );
            if let Some(preferred) = &self.preferred {
                assert_eq!(
                    account["preferred"] == true,
                    *preferred == name,
                    "{account}"
                );
            }
        }
    }

    fn messages_are_told_at_most_once(&self) {
        if self.lane.is_empty() {
            return;
        }
        let read = self.ok(&["read", &self.lane]);
        for text in self.sent.keys() {
            assert!(told(&read, text) <= 1, "{text} twice: {read}");
        }
    }

    fn laws(&mut self) {
        self.events_go_on_or_start_over();
        self.terminals_stay_as_they_were_answered();
        self.accounts_never_forget();
        self.messages_are_told_at_most_once();
        let lane = self
            .call(&["--json", "get", &self.lane])
            .unwrap_or_default();
        let lane: Value = serde_json::from_str(&lane).unwrap_or_default();
        let lives = ["starting", "running", "asleep", "done"];
        if !lives.contains(&lane["flow"]["state"].as_str().unwrap_or_default()) {
            self.sent.retain(|_, at| *at != self.lane);
            self.lane();
        }
    }

    fn settles(&mut self) {
        self.full(false);
        fault(&self.root, "");
        eventually(&self.root, "the link", || up(&self.root, "box"));
        let far = &self.kept[1];
        eventually(&self.root, "the far terminals", || {
            let listed = self.json(&["--on", "box", "ls"]);
            let names: BTreeSet<String> = (listed.as_array().expect("a list").iter())
                .filter_map(|t| t["name"].as_str()?.strip_prefix("box/").map(str::to_owned))
                .collect();
            far.there.is_subset(&names) && far.gone.is_disjoint(&names)
        });
        for (text, lane) in &self.sent {
            until(&self.root, "word of every message", SETTLE, || {
                told(&self.ok(&["read", lane]), text) == 1
            });
        }
        self.laws();
    }
}

fn told(read: &str, text: &str) -> usize {
    let line = |l: &&str| l.starts_with('>') && l.contains(text);
    read.lines().filter(line).count()
}

fn world(root: &Path) -> World {
    for dir in ["local", "remote"] {
        fs::create_dir_all(root.join(dir)).expect("a dir");
    }
    World::new(root.to_owned())
}

#[test]
fn a_blocked_account_stops_the_move_of_a_limited_lane() {
    let mut world = world(&temp_dir("laws-blocked"));
    let send = |limit| Op::Send {
        steer: false,
        limit,
    };
    for op in [send(true), Op::Add { blocked: true }, send(false)] {
        world.step(op);
    }
    eventually(&world.root, "the move that the folder stops", || {
        let lane = world.json(&["get", &world.lane]);
        let note = lane["reported"]["note"].as_str().unwrap_or_default();
        note.starts_with("moving the session to b: ")
    });
    world.laws();
    world.settles();
}

struct Share {
    part: usize,
    parts: usize,
    seen: AtomicUsize,
    broken: AtomicBool,
}

impl Share {
    const fn of(part: usize, parts: usize) -> Self {
        Self {
            part,
            parts,
            seen: AtomicUsize::new(0),
            broken: AtomicBool::new(false),
        }
    }

    fn run(&self, script: Vec<Op>) {
        let case = self.seen.fetch_add(1, Ordering::Relaxed);
        let shrinks = self.broken.load(Ordering::Relaxed);
        if !shrinks && case % self.parts != self.part {
            return;
        }
        self.broken.store(true, Ordering::Relaxed);
        let mut world = world(&temp_dir(&format!("laws-{}-{case}", self.part)));
        world.laws();
        for op in script {
            world.step(op);
            world.laws();
        }
        world.settles();
        self.broken.store(shrinks, Ordering::Relaxed);
    }
}

mod prop_every_law_holds_after_each_call_fault_and_restart_of_one_simulated_world {
    use super::*;

    macro_rules! parts {
        ($($name:ident: $part:literal),+) => {
            const PARTS: usize = [$($part),+].len();
            proptest! {
                #![proptest_config(ProptestConfig {
                    max_shrink_iters: 8,
                    ..ProptestConfig::with_cases(4)
                })]

                $(#[test]
                fn $name(script in ops()) {
                    static SHARE: Share = Share::of($part, PARTS);
                    SHARE.run(script);
                })+
            }
        };
    }

    parts!(a: 0, b: 1, c: 2, d: 3, e: 4, f: 5, g: 6, h: 7);
}
