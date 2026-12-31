use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead as _, ErrorKind, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use shed_client::Conn;
use shed_host::proto::{Method, Target, TerminalInfo};
use shed_host::providers::Catalog;
use shed_host::{Paths, clock};

use crate::acp::{events_until, is_state};
use crate::cloud::{git_in, merge_between_syncs, record_lab, repo, turn, vm_commit};
use crate::common::{Server, shed, temp_dir};

const AT_ONCE: usize = 12;

type Vars = BTreeMap<String, String>;
type Fields = BTreeMap<String, Want>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seed {
    bug: u64,
    #[serde(rename = "kind")]
    _kind: String,
    world: Vec<World>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct World {
    name: String,
    #[serde(default)]
    env: Vars,
    #[serde(default)]
    record: String,
    cloud: Option<Cloud>,
    run: Vec<String>,
    every: Option<Every>,
    #[serde(default)]
    over: Vec<Vars>,
    step: Vec<Step>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Every {
    Provider,
    ProviderWithAccounts,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cloud {
    #[serde(default)]
    vm: String,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Step {
    lane: Option<Vec<String>>,
    shed: Option<Vec<String>>,
    turn: Option<[String; 2]>,
    call: Option<Rpc>,
    clock: Option<u64>,
    commit: Option<[String; 2]>,
    merge: Option<String>,
    git: Option<Vec<String>>,
    write: Option<[String; 2]>,
    remove: Option<String>,
    read: Option<String>,
    absent: Option<String>,
    attach: Option<[String; 2]>,
    ticks: Option<u64>,
    fails: bool,
    until: bool,
    #[serde(rename = "as")]
    keep: Option<String>,
    said: Option<Want>,
    json: Fields,
    calls: Option<Calls>,
    get: BTreeMap<String, Fields>,
    shown: BTreeMap<String, Fields>,
    told: Option<Told>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rpc {
    method: String,
    params: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Calls {
    with: String,
    ends: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Told {
    lane: String,
    event: String,
    field: String,
    values: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Want {
    Like(Like),
    Gone(Gone),
    Is(Value),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Like {
    like: Option<String>,
    unlike: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gone {
    gone: bool,
}

fn fill(text: &str, vars: &Vars) -> String {
    vars.iter().fold(text.to_owned(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

fn fits(glob: &str, vars: &Vars, text: &str) -> bool {
    let mut parts = glob.split('*').map(|part| fill(part, vars));
    let first = parts.next().unwrap_or_default();
    let Some(last) = parts.next_back() else {
        return first == text;
    };
    let Some(mut left) = text.strip_prefix(&first) else {
        return false;
    };
    for part in parts {
        let Some((_, after)) = left.split_once(&part) else {
            return false;
        };
        left = after;
    }
    left.ends_with(&last)
}

impl Want {
    fn holds(&self, seen: Option<&Value>, vars: &Vars) -> bool {
        let seen = seen.filter(|v| !v.is_null());
        match self {
            Self::Gone(Gone { gone }) => seen.is_none() == *gone,
            Self::Is(Value::String(text)) => {
                seen.and_then(Value::as_str) == Some(&*fill(text, vars))
            }
            Self::Is(value) => seen == Some(value),
            Self::Like(Like { like, unlike }) => {
                assert!(like.is_some() || unlike.is_some(), "an empty rule");
                let Some(seen) = seen else {
                    return false;
                };
                let seen = seen
                    .as_str()
                    .map_or_else(|| seen.to_string(), str::to_owned);
                let fits = |glob: &String| fits(glob, vars, &seen);
                like.as_ref().is_none_or(fits) && !unlike.as_ref().is_some_and(fits)
            }
        }
    }
}

fn missed(what: &str, fields: &Fields, seen: &Value, vars: &Vars) -> Option<String> {
    let miss = fields.iter().find(|(at, want)| {
        let at = fill(at, vars);
        !want.holds(seen.pointer(&at), vars)
    });
    miss.map(|(at, want)| format!("{what} {at}: want {want:?} in {seen}"))
}

fn attached(dir: &Path, name: String, last: &str) -> String {
    let mut conn = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let target = Target { name };
    let _: TerminalInfo = conn.call(Method::Attach, &target).expect("attach");
    let (mut screen, _writer) = conn.split();
    let line = screen.get_ref();
    line.set_read_timeout(Some(clock::PATIENCE))
        .expect("a timeout");
    let mut seen = String::new();
    while !seen.contains(last) {
        let got = screen.fill_buf().expect("the screen");
        assert!(!got.is_empty(), "no {last:?}: {seen:?}");
        seen.push_str(&String::from_utf8_lossy(got));
        let read = got.len();
        screen.consume(read);
    }
    seen
}

struct Play {
    dir: PathBuf,
    root: PathBuf,
    server: Server,
    run: Vec<String>,
    vars: Vars,
}

impl Play {
    fn shed(&self, args: &[String], fails: bool) -> String {
        let args: Vec<_> = args.iter().map(|a| fill(a, &self.vars)).collect();
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        let out = shed(&self.dir, &args);
        assert_eq!(out.status.success(), !fails, "shed {args:?}: {out:?}");
        let said = if fails { out.stderr } else { out.stdout };
        String::from_utf8_lossy(&said).into_owned()
    }

    fn lane(&self, args: &[String]) -> Vec<String> {
        let (name, more) = args.split_first().expect("a lane's name");
        let label = format!("run={name}");
        let named = ["--name", name, "--label", &label].map(str::to_owned);
        [&self.run[..], &named, more].concat()
    }

    fn call(&self, rpc: &Rpc) -> String {
        let method = Method::parse(&rpc.method).expect("a method");
        let params: Value =
            serde_json::from_str(&fill(&rpc.params.to_string(), &self.vars)).expect("parameters");
        let mut client = Conn::connect(&Paths::in_dir(&self.dir).socket).expect("connect");
        let answer: Value = client.call(method, &params).expect("an answer");
        answer.to_string()
    }

    fn act(&mut self, step: &Step) -> Result<String, String> {
        let fill = |text: &String| fill(text, &self.vars);
        let repo = self.dir.join("repo");
        let mut said = Vec::new();
        if let Some(args) = &step.lane {
            said.push(self.shed(&self.lane(args), step.fails));
        }
        if let Some(args) = &step.shed {
            said.push(self.shed(args, step.fails));
        }
        if let Some([lane, text]) = &step.turn {
            said.push(turn(&self.dir, &fill(lane), &fill(text)));
        }
        if let Some(rpc) = &step.call {
            said.push(self.call(rpc));
        }
        if let Some(secs) = step.clock {
            self.server.1.jump(Duration::from_secs(secs));
            said.push(String::new());
        }
        if let Some([vm, file]) = &step.commit {
            said.push(vm_commit(
                &self.root.join(fill(vm)).join("repo"),
                &fill(file),
            ));
        }
        if let Some(commit) = &step.merge {
            merge_between_syncs(&repo, &fill(commit));
            said.push(String::new());
        }
        if let Some(args) = &step.git {
            let args: Vec<_> = args.iter().map(fill).collect();
            let args: Vec<_> = args.iter().map(String::as_str).collect();
            said.push(git_in(&repo, &args));
        }
        if let Some([path, text]) = &step.write {
            let mut open = fs::File::options();
            let open = open.write(true).create(true).truncate(true).mode(0o600);
            let written = open.open(fill(path));
            written
                .and_then(|mut f| f.write_all(fill(text).as_bytes()))
                .expect("written");
            said.push(String::new());
        }
        if let Some(path) = &step.remove {
            fs::remove_file(fill(path)).expect("removed");
            said.push(String::new());
        }
        if let Some(path) = &step.read {
            let path = fill(path);
            match fs::read_to_string(&path) {
                Ok(text) => said.push(text),
                Err(e) if e.kind() == ErrorKind::NotFound => return Err(format!("no {path}")),
                Err(e) => panic!("{path}: {e}"),
            }
        }
        if let Some(path) = &step.absent {
            let path = fill(path);
            let found = fs::exists(&path).expect("looked for");
            assert!(!found, "{path} is there");
            said.push(String::new());
        }
        if let Some([lane, last]) = &step.attach {
            said.push(attached(&self.dir, fill(lane), &fill(last)));
        }
        assert!(said.len() <= 1, "a step does one thing");
        Ok(said.pop().unwrap_or_default())
    }

    fn unsaid(&self, step: &Step, said: &str) -> Option<String> {
        let text = Value::from(said.trim_end());
        if let Some(want) = step.said.as_ref()
            && !want.holds(Some(&text), &self.vars)
        {
            return Some(format!("want {want:?}, said {text}"));
        }
        if let Some(Calls { with, ends }) = &step.calls {
            let calls = said.lines().map(serde_json::from_str::<Vec<String>>);
            let calls = calls.map(|c| c.expect("a call's words"));
            let calls = calls.filter(|c| c.contains(with));
            let seen: BTreeSet<_> = calls.filter_map(|mut c| c.pop()).collect();
            if seen.len() != *ends {
                return Some(format!("want {ends} ends of {with:?} calls, saw {seen:?}"));
            }
        }
        if step.json.is_empty() {
            return None;
        }
        let whole = said.trim_end();
        let read = match step.turn {
            Some(_) => whole.lines().last().unwrap_or_default(),
            None => whole,
        };
        match serde_json::from_str(read) {
            Ok(seen) => missed("said", &step.json, &seen, &self.vars),
            Err(e) => Some(format!("no JSON ({e}): {text}")),
        }
    }

    fn json(&self, args: &[&str]) -> Value {
        let args: Vec<_> = args.iter().map(|&a| a.to_owned()).collect();
        serde_json::from_str(&self.shed(&args, false)).expect("JSON")
    }

    fn unmet(&self, step: &Step) -> Option<String> {
        let mut each = step.get.iter().chain(&step.shown);
        let missed_by_get = each.find_map(|(lane, fields)| {
            let info = self.json(&["get", "--json", lane]);
            missed(&format!("get {lane}"), fields, &info, &self.vars)
        });
        if missed_by_get.is_some() || step.shown.is_empty() {
            return missed_by_get;
        }
        let all = self.json(&["ls", "--json"]);
        let all = all.as_array().expect("a list");
        step.shown.iter().find_map(|(lane, fields)| {
            let name = fill(lane, &self.vars);
            let row = all.iter().find(|t| t["name"] == *name);
            let row = row.unwrap_or_else(|| panic!("ls has no {name}"));
            missed(&format!("ls {lane}"), fields, row, &self.vars)
        })
    }

    fn step(&mut self, step: &Step) {
        let mut said = self.act(step);
        let mut miss = None;
        let met = clock::poll(clock::PATIENCE, || {
            if let Some(secs) = step.ticks {
                self.server.1.advance(Duration::from_secs(secs));
            }
            miss = match &said {
                Ok(said) => self.unsaid(step, said),
                Err(why) => Some(why.clone()),
            };
            if step.until && miss.is_some() {
                said = self.act(step);
                return false;
            }
            assert!(miss.is_none(), "{miss:?}");
            if let (Some(name), Ok(said)) = (&step.keep, &said) {
                let kept = said.trim_end().to_owned();
                self.vars.insert(name.clone(), kept);
            }
            miss = self.unmet(step);
            miss.is_none()
        });
        assert!(met, "timed out: {}", miss.unwrap_or_default());
        if let Some(told) = &step.told {
            let lane = fill(&told.lane, &self.vars);
            let events = events_until(&self.dir, &lane, is_state("done"));
            let events = events
                .iter()
                .map(|l| serde_json::from_str::<Value>(l).expect("JSON"));
            let mut values: Vec<_> = events
                .filter(|e| e["event"] == *told.event)
                .map(|e| e.pointer(&told.field).cloned().unwrap_or_default())
                .collect();
            values.dedup();
            assert_eq!(values, told.values, "{lane}'s {} events", told.event);
        }
    }
}

fn lab(name: &str, world: &World) -> (PathBuf, PathBuf, Server) {
    let env: Vec<_> = world.env.iter().map(|(k, v)| (&**k, &**v)).collect();
    if let Some(cloud) = &world.cloud {
        let (dir, root, server) = record_lab(name, true, &env, (&world.record, &cloud.vm));
        repo(&dir);
        fs::create_dir_all(dir.join("work")).expect("a folder");
        return (dir, root, server);
    }
    let dir = temp_dir(name);
    if !world.record.is_empty() {
        let providers = Paths::in_dir(&dir).providers();
        fs::create_dir_all(&providers).expect("the providers' folder");
        fs::write(providers.join("fake.toml"), &world.record).expect("the record");
    }
    let server = Server::with_env(&dir, "3600", &env);
    (dir.clone(), dir, server)
}

fn rows(world: &World) -> Vec<Vars> {
    let mut rows = world.over.clone();
    if let Some(every) = world.every {
        let records = Catalog::built_in();
        let records = records.iter().map(|e| &e.provider);
        let records = records.filter(|p| {
            every == Every::Provider || p.config_dir_var.is_some() || p.balance.is_some()
        });
        rows.extend(records.map(|p| {
            let (id, agent) = (p.id.clone(), p.agent.clone());
            [("id".to_owned(), id), ("agent".to_owned(), agent)].into()
        }));
        assert!(!rows.is_empty(), "no built-in record");
    }
    if rows.is_empty() {
        rows.push(Vars::new());
    }
    rows
}

fn play(bug: u64, world: &World) {
    let (dir, root, server) = lab(&format!("w{bug}-{}", world.name), world);
    let path = |p: &Path| p.to_str().expect("utf-8").to_owned();
    let mut vars: Vars = [
        ("dir".to_owned(), path(&dir)),
        ("root".to_owned(), path(&root)),
        (
            "tests".to_owned(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests").to_owned(),
        ),
    ]
    .into();
    let mut play = Play {
        dir,
        root,
        server,
        run: world.run.clone(),
        vars: Vars::new(),
    };
    for (n, row) in rows(world).into_iter().enumerate() {
        vars.insert("n".to_owned(), n.to_string());
        play.vars = vars.clone();
        play.vars.extend(row.clone());
        for (at, step) in world.step.iter().enumerate() {
            let step = std::panic::AssertUnwindSafe(|| play.step(step));
            if let Err(why) = std::panic::catch_unwind(step) {
                eprintln!("bug-{bug}.toml, world {}, step {at}, {row:?}", world.name);
                std::panic::resume_unwind(why);
            }
        }
    }
}

fn seeds() -> Vec<Seed> {
    seeds_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../shed-server/tests/seeds"))
}

fn seeds_in(dir: &Path) -> Vec<Seed> {
    let files = fs::read_dir(dir).expect("the seeds");
    let files = files.map(|e| e.expect("entry").path());
    let files = files.filter(|f| f.extension().is_some_and(|e| e == "toml"));
    let texts = files.map(|f| fs::read_to_string(f).expect("a seed"));
    let tables = texts.map(|t| toml::from_str::<toml::Table>(&t).expect("a seed's TOML"));
    let worlds = tables.filter(|t| t["kind"].as_str() == Some("world"));
    worlds
        .map(|t| t.try_into().expect("a world seed"))
        .collect()
}

pub(crate) fn recordings_played(folder: &str) -> Vec<String> {
    let seeds = seeds();
    let worlds = seeds.iter().flat_map(|seed| &seed.world);
    let mut played: Vec<_> = worlds.flat_map(|w| played_by(w, folder)).collect();
    played.sort();
    played
}

fn played_by(world: &World, folder: &str) -> Vec<String> {
    let steps = world.step.iter().filter(|s| !s.fails);
    let lanes = steps.filter_map(|s| s.lane.as_deref());
    let files: Vec<_> = lanes.filter_map(replayed).collect();
    let folder = format!("{{tests}}{folder}");
    let named = |row: Vars| {
        let files = files.iter().map(move |file| fill(file, &row));
        files.filter_map(|f| f.strip_prefix(&folder).map(str::to_owned))
    };
    rows(world).into_iter().flat_map(named).collect()
}

fn replayed(lane: &[String]) -> Option<&str> {
    let command = lane.iter().map(String::as_str).skip_while(|w| *w != "--");
    let command: Vec<_> = command.skip(1).collect();
    match command[..] {
        ["python3", "{tests}/replay.py", file, ..] => Some(file),
        _ => None,
    }
}

#[test]
fn every_world_seed_holds() {
    let seeds = seeds();
    let worlds: Vec<_> = seeds
        .iter()
        .flat_map(|seed| seed.world.iter().map(|w| (seed.bug, w)))
        .collect();
    assert!(!worlds.is_empty(), "no world seed");
    let next = AtomicUsize::new(0);
    let plays = || {
        let mut failed = Vec::new();
        while let Some((bug, world)) = worlds.get(next.fetch_add(1, Relaxed)) {
            if std::panic::catch_unwind(|| play(*bug, world)).is_err() {
                failed.push((*bug, &world.name));
            }
        }
        failed
    };
    let failed: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..AT_ONCE).map(|_| s.spawn(plays)).collect();
        let ended = threads.into_iter();
        ended
            .flat_map(|thread| thread.join().expect("played"))
            .collect()
    });
    assert!(failed.is_empty(), "these worlds do not hold: {failed:?}");
}

#[test]
fn a_rule_reads_text_by_its_stars_and_a_field_by_its_value() {
    let vars: Vars = [("kept".to_owned(), "refs/a".to_owned())].into();
    let read = |rule: &str| toml::from_str::<Fields>(&format!("at = {rule}")).expect("a rule");
    let holds = |rule: &str, seen: Value| read(rule)["at"].holds(Some(&seen), &vars);
    assert!(holds(r#"{ like = "*b*{kept}" }"#, json!("a b, refs/a")));
    assert!(!holds(r#"{ like = "*b*{kept}" }"#, json!("refs/a b")));
    assert!(!holds(r#"{ like = "a" }"#, json!("a b")));
    assert!(!holds(r#"{ like = "*a*", unlike = "*b*" }"#, json!("a b")));
    assert!(!holds(r#"{ unlike = "b" }"#, Value::Null));
    assert!(holds("{ gone = true }", Value::Null) && !holds("{ gone = true }", json!("a")));
    assert!(holds(r#""{kept}""#, json!("refs/a")) && !holds("false", Value::Null));
    assert!(holds("[1]", json!([1])) && !holds("1", json!("1")));
}

#[test]
fn a_filled_star_is_a_star() {
    let vars: Vars = [("says".to_owned(), "key: ****-000 is".to_owned())].into();
    let holds = |rule: &str, seen: &str| {
        let rule = toml::from_str::<Fields>(&format!("at = {rule}")).expect("a rule");
        rule["at"].holds(Some(&json!(seen)), &vars)
    };
    for (seen, masked) in [
        ("auth: your key: ****-000 is invalid", true),
        ("auth: your key: -000 is invalid", false),
        ("auth: your key: unmasked-000 is invalid", false),
        ("auth: your key: ***-000 is invalid", false),
        ("auth: your key: **a**-000 is invalid", false),
    ] {
        assert_eq!(
            holds(r#"{ like = "auth: *{says}*" }"#, seen),
            masked,
            "{seen}"
        );
        assert_eq!(holds(r#"{ unlike = "*{says}*" }"#, seen), !masked, "{seen}");
    }
    assert!(holds(r#"{ like = "{says}" }"#, "key: ****-000 is"));
    assert!(!holds(r#"{ like = "{says}" }"#, "key: unmasked-000 is"));
}

#[test]
fn only_the_file_replay_reads_is_played() {
    let world = r#"
        name = "lanes"
        run = ["run"]
        over = [{ file = "a" }, { file = "b" }]
        step = [
          { lane = ["r", "--", "python3", "{tests}/replay.py", "{tests}/kept/{file}.jsonl", "{tests}/kept/trailing.jsonl"] },
          { lane = ["o", "--", "python3", "{tests}/replay.py", "{tests}/other/o.jsonl", "{tests}/kept/trailing.jsonl"] },
          { lane = ["f", "--", "fake-acp", "{tests}/replay.py", "{tests}/kept/unread.jsonl"] },
          { lane = ["l", "--label", "{tests}/kept/label.jsonl", "--", "fake-acp"] },
          { fails = true, lane = ["n", "--", "python3", "{tests}/replay.py", "{tests}/kept/refused.jsonl"] },
          { shed = ["send", "r", "{tests}/kept/sent.jsonl"] },
        ]
    "#;
    let world = toml::from_str::<World>(world).expect("a world");
    assert_eq!(played_by(&world, "/kept/"), ["a.jsonl", "b.jsonl"]);
}

#[test]
fn only_a_toml_file_is_a_seed() {
    let dir = temp_dir("world-seeds");
    let seed = "bug = 7\nkind = \"world\"\nworld = []\n";
    fs::write(dir.join("bug-7.toml"), seed).expect("a seed");
    fs::write(dir.join("bug-7.toml~"), seed).expect("a backup");
    fs::write(dir.join(".DS_Store"), [0xff, 0x00]).expect("a stray file");
    fs::create_dir(dir.join("more")).expect("a folder");
    let bugs: Vec<_> = seeds_in(&dir).iter().map(|seed| seed.bug).collect();
    assert_eq!(bugs, [7]);
}

#[test]
fn a_step_fails_on_what_is_not_there_and_on_what_should_not_be() {
    let world = |step: &str| {
        let world = format!("name = \"steps\"\nrun = [\"run\"]\nstep = [{step}]");
        toml::from_str::<World>(&world).expect("a world")
    };
    let holds = world(
        r#"
        { absent = "{dir}/empty" },
        { write = ["{dir}/empty", ""] },
        { read = "{dir}/empty", said = "" },
        { write = ["{dir}/calls", "[\"up\", \"1\"]\n[\"up\", \"2\"]\n[\"down\", \"3\"]\n"] },
        { read = "{dir}/calls", calls = { with = "up", ends = 2 } },
        { write = ["{dir}/whole", "{\"a\":\n1}\n"] },
        { read = "{dir}/whole", json."/a" = 1 },
        { write = ["{dir}/broken", "garbage\n{\"a\":1}\n"] },
        { lane = ["here", "--", "sleep", "60"], shown.here = { "/name" = "here", "/session" = { gone = true } } },
        "#,
    );
    let fails = world(
        r#"
        { read = "{dir}/none", said = "" },
        { read = "{dir}", said = "" },
        { absent = "{dir}/empty" },
        { read = "{dir}/calls", calls = { with = "down", ends = 2 } },
        { read = "{dir}/broken", json."/a" = 1 },
        { get.lost = { "/session" = { gone = true } } },
        { shown.lost = { "/session" = { gone = true } } },
        "#,
    );
    let (dir, root, server) = lab("world-steps", &holds);
    let vars = [("dir".to_owned(), dir.to_str().expect("utf-8").to_owned())].into();
    let run = holds.run.clone();
    let mut play = Play {
        dir,
        root,
        server,
        run,
        vars,
    };
    for step in &holds.step {
        play.step(step);
    }
    for (at, step) in fails.step.iter().enumerate() {
        let step = std::panic::AssertUnwindSafe(|| play.step(step));
        assert!(std::panic::catch_unwind(step).is_err(), "step {at} holds");
    }
}
