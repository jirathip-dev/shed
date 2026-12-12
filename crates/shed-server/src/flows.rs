use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_core::proctree::{self, ProcessTable as _};
use shed_proto::flow::{
    Differs, Disagreement, Flow, FlowReport, Mode, Step, Table, Tracker, Within, account::Account,
    key::Key, link::Link, terminal::Terminal,
};
use shed_proto::{BUILD, LsParams, Method, State, TerminalInfo};

use crate::call::blocking;
use crate::links::Links;
use crate::{Shared, lock};

pub(crate) mod account;
mod key;
pub(crate) mod link;
pub(crate) mod machine;
mod shadow;
mod terminal;

pub(crate) use shadow::report;

const MODE: Mode = Mode::Shadow;

pub(crate) struct Seen<T: Table> {
    id: String,
    view: String,
    facts: Vec<T::Fact>,
    code: &'static str,
    agrees: &'static [T::State],
}

impl<T: Table> Seen<T> {
    fn new(
        id: String,
        view: String,
        facts: Vec<T::Fact>,
        code: &'static str,
        agrees: &'static [T::State],
    ) -> Self {
        Self {
            id,
            view,
            facts,
            code,
            agrees,
        }
    }
}

pub(crate) trait Shadow: Table {
    const GONE: Option<Self::Fact>;
    const UNDONE: &'static [Self::Action];
}

struct Out {
    now: u64,
    lines: Vec<Disagreement>,
}

struct Subject<T: Table> {
    tracker: Tracker<T>,
    code: &'static str,
    agrees: &'static [T::State],
    fact: String,
    differs: Option<u64>,
    told: bool,
}

impl<T: Table> Subject<T> {
    fn line(&self, id: &str, kind: Differs, row: &str, table: String, now: u64) -> Disagreement {
        Disagreement {
            at: now,
            build: BUILD.to_owned(),
            flow: T::NAME,
            id: id.to_owned(),
            kind,
            row: row.to_owned(),
            fact: self.fact.clone(),
            table,
            code: self.code.to_owned(),
        }
    }
}

fn name(debug: impl Debug, sep: char) -> String {
    let mut out = String::new();
    for c in format!("{debug:?}").chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push(sep);
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

pub(crate) fn wire(state: impl Serialize) -> String {
    let value = serde_json::to_value(state).unwrap_or_default();
    value.as_str().unwrap_or_default().to_owned()
}

fn count<T: Table>(report: &mut FlowReport, step: &Step<T>, fact: &str) {
    let count = |map: &mut BTreeMap<String, u64>, key: &str| {
        *map.entry(key.to_owned()).or_default() += 1;
    };
    count(&mut report.fired, step.row.id);
    if step.unexpected {
        count(&mut report.unexpected, step.row.id);
    }
    if let Some(why) = step.stuck {
        count(&mut report.stuck, why);
    }
    report.never_seen.retain(|f| f != fact);
}

fn fresh<T: Table>(kept: &[FlowReport], mode: Mode) -> FlowReport {
    let report = kept.iter().find(|r| r.flow == T::NAME).cloned();
    let report = report.unwrap_or_else(|| FlowReport {
        flow: T::NAME,
        mode,
        subjects: 0,
        fired: BTreeMap::new(),
        never_seen: (T::FACTS.iter().filter(|f| **f != T::GAVE_UP))
            .map(|f| name(f, '_'))
            .collect(),
        unexpected: BTreeMap::new(),
        stuck: BTreeMap::new(),
        disagreements: Vec::new(),
    });
    FlowReport { mode, ..report }
}

pub(crate) struct Driven<T: Table> {
    tracker: Mutex<Tracker<T>>,
    report: Arc<Mutex<FlowReport>>,
}

impl<T: Table> Driven<T> {
    pub(crate) fn new(report: &Arc<Mutex<FlowReport>>, now: u64) -> Self {
        let tracker = Mutex::new(Tracker::new(now));
        let report = Arc::clone(report);
        Self { tracker, report }
    }

    pub(crate) fn resume(report: &Arc<Mutex<FlowReport>>, kept: &Flow<T::State>) -> Self {
        let tracker = Mutex::new(Tracker::resume(kept));
        let report = Arc::clone(report);
        Self { tracker, report }
    }

    pub(crate) fn kept(&self) -> Flow<T::State> {
        lock(&self.tracker).kept()
    }

    pub(crate) fn on(&self, fact: T::Fact, now: u64) -> Option<T::Action> {
        let step = lock(&self.tracker).on(fact, now);
        count(&mut lock(&self.report), &step, &name(fact, '_'));
        let every = step
            .row
            .clock
            .is_some_and(|c| matches!(c.within, Within::Every(_)));
        step.run.filter(|_| step.to != step.from || !every)
    }

    pub(crate) fn tick(&self, now: u64) -> Option<T::Action> {
        let step = lock(&self.tracker).tick(now)?;
        if step.stuck.is_some() {
            count(&mut lock(&self.report), &step, &name(T::GAVE_UP, '_'));
        }
        step.run
    }
}

pub(crate) fn driven<T: Table>() -> Arc<Mutex<FlowReport>> {
    Arc::new(Mutex::new(fresh::<T>(&[], Mode::Drive)))
}

fn record<T: Shadow>(
    report: &mut FlowReport,
    id: &str,
    s: &Subject<T>,
    step: &Step<T>,
    tell: bool,
    out: &mut Out,
) {
    count(report, step, &s.fact);
    if let Some(act) = step.run.filter(|a| tell && T::UNDONE.contains(a)) {
        let line = s.line(id, Differs::Action, step.row.id, name(act, '-'), out.now);
        out.lines.push(line);
    }
}

struct Shadowed<T: Shadow> {
    subjects: BTreeMap<String, Subject<T>>,
    seen: BTreeMap<String, String>,
    report: FlowReport,
}

impl<T: Shadow> Shadowed<T> {
    fn new(kept: &[FlowReport]) -> Self {
        Self {
            subjects: BTreeMap::new(),
            seen: BTreeMap::new(),
            report: fresh::<T>(kept, MODE),
        }
    }

    fn step(&mut self, id: &str, s: &mut Subject<T>, fact: T::Fact, tell: bool, out: &mut Out) {
        let step = s.tracker.on(fact, out.now);
        s.fact = name(fact, '_');
        record(&mut self.report, id, s, &step, tell, out);
    }

    fn observe(&mut self, all: Vec<Seen<T>>, out: &mut Out) {
        let ids: BTreeSet<&str> = all.iter().map(|s| s.id.as_str()).collect();
        let gone = self.seen.keys().filter(|k| !ids.contains(k.as_str()));
        for id in gone.cloned().collect::<Vec<_>>() {
            self.seen.remove(&id);
            let (Some(mut s), Some(fact)) = (self.subjects.remove(&id), T::GONE) else {
                continue;
            };
            s.code = "none";
            self.step(&id, &mut s, fact, true, out);
            let state = s.tracker.state();
            if state != T::START {
                let row = s.tracker.kept().row;
                out.lines
                    .push(s.line(&id, Differs::State, &row, wire(state), out.now));
            }
        }
        for seen in all {
            if self.seen.get(&seen.id) == Some(&seen.view) {
                continue;
            }
            let old = self.subjects.remove(&seen.id);
            let tell = old.is_some();
            let mut s = old.unwrap_or_else(|| Subject {
                tracker: Tracker::new(out.now),
                code: "",
                agrees: &[],
                fact: String::new(),
                differs: None,
                told: false,
            });
            (s.code, s.agrees) = (seen.code, seen.agrees);
            for fact in seen.facts {
                self.step(&seen.id, &mut s, fact, tell, out);
            }
            self.subjects.insert(seen.id.clone(), s);
            self.seen.insert(seen.id, seen.view);
        }
    }

    fn tick(&mut self, out: &mut Out) {
        let now = out.now;
        for (id, s) in &mut self.subjects {
            if let Some(step) = s.tracker.tick(now).filter(|st| st.stuck.is_some()) {
                s.fact = name(T::GAVE_UP, '_');
                record(&mut self.report, id, s, &step, true, out);
            }
            let state = s.tracker.state();
            if s.agrees.contains(&state) {
                (s.differs, s.told) = (None, false);
                continue;
            }
            let since = *s.differs.get_or_insert(now);
            if !s.told && now > since + 2 {
                s.told = true;
                let row = s.tracker.kept().row;
                out.lines
                    .push(s.line(id, Differs::State, &row, wire(state), now));
            }
        }
        self.report.subjects = u64::try_from(self.subjects.len()).unwrap_or(u64::MAX);
    }
}

struct Runner {
    state: PathBuf,
    terminal: Shadowed<Terminal>,
    key: Shadowed<Key>,
}

impl Runner {
    fn new(state: &Path) -> Self {
        let kept = shadow::counts(state);
        Self {
            state: state.to_owned(),
            terminal: Shadowed::new(&kept),
            key: Shadowed::new(&kept),
        }
    }

    fn reports(&self, link: &FlowReport, machine: &FlowReport) -> Vec<FlowReport> {
        [
            &self.terminal.report,
            link,
            machine,
            &account::report(),
            &self.key.report,
        ]
        .map(FlowReport::clone)
        .into()
    }

    fn tick(&mut self, out: &mut Out) {
        self.terminal.tick(out);
        self.key.tick(out);
    }

    async fn often(&mut self, registry: &Shared, out: &mut Out) {
        let (infos, leaders) = {
            let reg = lock(registry);
            (reg.ls(&LsParams::default()), reg.leaders())
        };
        let seen = |t: &TerminalInfo| self.terminal.seen.get(&t.name).map(String::as_str);
        let exited =
            (infos.iter()).any(|t| t.state == State::Exited && seen(t) != Some("exited:true"));
        let procs = blocking(move || exited.then(|| proctree::system().list().ok()).flatten());
        let procs = procs.await.ok().flatten();
        let seen = terminal::observe(&infos, &leaders, procs.as_deref(), &self.terminal.seen);
        self.terminal.observe(seen, out);
    }

    async fn seldom(&mut self, registry: &Shared, links: &Links, out: &mut Out) {
        let state = self.state.clone();
        let dir = lock(registry).providers.clone();
        let read = move || {
            let store = Store::beside(&state);
            let records = crate::accounts::records_in(&dir).into_iter();
            let accounts: Vec<_> = records.map(|r| (store.ls(&r), r)).collect();
            (accounts, Keys::beside(&state).ls())
        };
        let Ok((accounts, keys)) = blocking(read).await else {
            return;
        };
        {
            let reg = lock(registry);
            for (all, record) in accounts {
                crate::accounts::flowed(&reg, &record, all);
            }
        }
        let mut there = BTreeMap::new();
        let machines: BTreeSet<&str> = keys
            .iter()
            .filter_map(|k| Some(k.terminal.split_once('/')?.0))
            .collect();
        for m in machines {
            let ls = links.call(m, Method::Ls, serde_json::json!({}));
            let ls = tokio::time::timeout(Duration::from_secs(10), ls).await;
            let ls = ls.ok().and_then(Result::ok);
            let ls = ls.and_then(|v| serde_json::from_value::<Vec<TerminalInfo>>(v).ok());
            there.insert(m.to_owned(), ls);
        }
        self.key.observe(key::observe(&keys, &there), out);
    }
}

pub(crate) async fn run(registry: Shared, links: Arc<Links>) {
    let state = lock(&registry).path.clone();
    let mut runner = Runner::new(&state);
    let kept = shadow::counts(&state);
    links.resume(&fresh::<Link>(&kept, Mode::Drive));
    account::resume(&fresh::<Account>(&kept, Mode::Drive));
    let mut up = Vec::new();
    for n in 0u64.. {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let now = shed_core::clock::unix_now();
        let mut out = Out {
            now,
            lines: Vec::new(),
        };
        links.tick(now);
        machine::tick(&links, &registry, now, n % 60 == 0);
        if n % 2 == 0 {
            runner.often(&registry, &mut out).await;
        }
        let was = std::mem::replace(&mut up, links.up());
        let seldom = n % 60 == 0 || was != up;
        if seldom {
            runner.seldom(&registry, &links, &mut out).await;
        }
        runner.tick(&mut out);
        account::tick(now);
        account::act(&registry, &links).await;
        let counts = seldom.then(|| runner.reports(&links.flow(), &links.machines.flow()));
        let (file, found) = (state.clone(), out.lines);
        blocking(move || shadow::write(&file, &found, counts.as_deref()).ok())
            .await
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use serde_json::json;
    use shed_core::proctree::{self, ProcessTable as _};
    use shed_proto::flow::{Differs, FlowReport};
    use shed_proto::{KeyState, LsParams, ProxyKey};

    use super::*;
    use crate::registry::Registry;

    fn out(now: u64) -> Out {
        Out {
            now,
            lines: Vec::new(),
        }
    }

    fn flow(reports: &[FlowReport], name: shed_proto::flow::FlowName) -> &FlowReport {
        reports.iter().find(|r| r.flow == name).unwrap()
    }

    fn group_alive(pgid: i32) -> bool {
        let procs = proctree::system().list().unwrap();
        procs.iter().any(|p| p.pgid == pgid && !p.zombie)
    }

    #[tokio::test]
    async fn a_program_that_leaves_a_child_is_one_end_tree_line_then_stuck_then_gone() {
        let state = crate::temp_dir("flows-terminal").join("state.json");
        let mut reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).unwrap();
        let cmd = ["sh", "-c", "trap '' HUP; sleep 60 & exit 3"];
        let run = json!({"name": "left", "cwd": "/", "cmd": cmd});
        reg.run(serde_json::from_value(run).unwrap(), "test")
            .unwrap();
        let mut runner = Runner::new(&state);
        let observe = |reg: &Registry, runner: &mut Runner, out: &mut Out| {
            let procs = proctree::system().list().unwrap();
            let infos = reg.ls(&LsParams::default());
            let seen =
                terminal::observe(&infos, &reg.leaders(), Some(&procs), &runner.terminal.seen);
            runner.terminal.observe(seen, out);
        };
        let mut o = out(0);
        observe(&reg, &mut runner, &mut o);
        let term = Arc::clone(reg.live("left").unwrap());
        let leader = term.pid();
        let deadline = shed_core::clock::now() + Duration::from_secs(10);
        term.wait_until(|_| false, Some(deadline)).await.unwrap();
        reg.refresh().unwrap();
        assert!(group_alive(leader), "the child outlives its program");
        let mut o = out(5);
        observe(&reg, &mut runner, &mut o);
        for now in [15, 25, 35] {
            o.now = now;
            runner.tick(&mut o);
        }
        proctree::kill_tree(&proctree::system(), leader, Duration::ZERO, || {});
        for _ in 0..100 {
            if !group_alive(leader) {
                break;
            }
            shed_core::clock::sleep(Duration::from_millis(50));
        }
        o.now = 40;
        observe(&reg, &mut runner, &mut o);
        runner.tick(&mut o);
        assert_eq!(o.lines.len(), 1, "{:?}", o.lines);
        let got = &o.lines[0];
        assert_eq!((got.kind, got.row.as_str()), (Differs::Action, "T9"));
        assert_eq!(
            (got.table.as_str(), got.code.as_str()),
            ("end-tree", "exited")
        );
        let state_now = runner.terminal.subjects["left"].tracker.state();
        assert_eq!(state_now, shed_proto::flow::Life::Gone);
        shadow::write(
            &state,
            &o.lines,
            Some(
                &runner.reports(
                    &driven::<Link>().lock().unwrap(),
                    &driven::<shed_proto::flow::machine::Machine>()
                        .lock()
                        .unwrap(),
                ),
            ),
        )
        .unwrap();
        let report = report(&state, None, 40);
        let terminal = flow(&report.flows, shed_proto::flow::FlowName::Terminal);
        assert_eq!(terminal.stuck.get("tree-left"), Some(&1));
        assert_eq!(terminal.fired.get("T26"), Some(&1));
        assert!(!terminal.never_seen.contains(&"empty".to_owned()));
        assert_eq!(terminal.disagreements[0].sample, "left");
    }

    fn key(state: KeyState) -> ProxyKey {
        ProxyKey {
            id: "3f9a1c2e".into(),
            terminal: "box/lane".into(),
            provider: "agent".into(),
            account: "work".into(),
            created: 0,
            state,
        }
    }

    #[test]
    fn a_key_today_s_code_ends_under_a_running_lane_is_one_state_line_in_the_report() {
        let state = crate::temp_dir("flows-key").join("state.json");
        let lane = json!({"name": "box/lane", "labels": {}, "cwd": "/", "cmd": ["agent"],
            "keep": false, "state": "running", "exit": null, "pid": 7});
        let there = BTreeMap::from([(
            "box".to_owned(),
            Some(vec![serde_json::from_value(lane).unwrap()]),
        )]);
        let mut runner = Runner::new(&state);
        let mut o = out(0);
        runner
            .key
            .observe(key::observe(&[key(KeyState::Live)], &there), &mut o);
        runner.tick(&mut o);
        o.now = 60;
        runner
            .key
            .observe(key::observe(&[key(KeyState::Ended)], &there), &mut o);
        for now in 60..=70 {
            o.now = now;
            runner.tick(&mut o);
        }
        assert_eq!(o.lines.len(), 1, "{:?}", o.lines);
        let got = &o.lines[0];
        assert_eq!((got.kind, got.at), (Differs::State, 63));
        assert_eq!((got.table.as_str(), got.code.as_str()), ("in_use", "ended"));
        shadow::write(
            &state,
            &o.lines,
            Some(
                &runner.reports(
                    &driven::<Link>().lock().unwrap(),
                    &driven::<shed_proto::flow::machine::Machine>()
                        .lock()
                        .unwrap(),
                ),
            ),
        )
        .unwrap();
        let shown = report(&state, Some(61), 70);
        let keys = flow(&shown.flows, shed_proto::flow::FlowName::Key);
        assert_eq!((keys.mode, keys.subjects), (Mode::Shadow, 1));
        assert_eq!(keys.disagreements[0].count, 1);
        assert!(!keys.never_seen.contains(&"alive".to_owned()));
        assert!(keys.never_seen.contains(&"refused".to_owned()));
        assert!(
            report(&state, Some(64), 70)
                .flows
                .iter()
                .all(|f| f.disagreements.is_empty())
        );
    }

    #[test]
    fn a_dropped_link_dials_three_times_twenty_seconds_apart_then_is_down_and_dials_each_minute() {
        use shed_proto::flow::link::{Action, Fact, State};
        let report = driven::<Link>();
        let link = Driven::<Link>::new(&report, 0);
        assert_eq!(link.on(Fact::Dialed, 0), Some(Action::Learn));
        assert_eq!(link.on(Fact::Closed, 5), Some(Action::Dial));
        assert_eq!(link.on(Fact::DialFailed, 6), None);
        let ticks: Vec<_> = (6..=125)
            .filter_map(|now| Some((now, link.tick(now)?)))
            .collect();
        assert_eq!(
            ticks,
            [
                (25, Action::Dial),
                (45, Action::Dial),
                (65, Action::Dial),
                (125, Action::Dial)
            ]
        );
        assert_eq!(link.kept().state, State::Down);
        assert_eq!(link.on(Fact::DialFailed, 126), None, "no dial at once");
        assert_eq!(link.tick(185), None);
        assert_eq!(link.tick(186), Some(Action::Dial));
        let report = report.lock().unwrap();
        assert_eq!(report.stuck.get("link-down"), Some(&1));
        assert_eq!(
            (report.fired.get("L7"), report.fired.get("L2")),
            (Some(&1), Some(&1))
        );
    }

    #[test]
    fn a_late_call_slows_the_link_and_each_one_gets_a_fresh_connection_until_four_beats() {
        use shed_proto::flow::link::{Action, Fact, State};
        let link = Driven::<Link>::new(&driven::<Link>(), 0);
        link.on(Fact::Dialed, 0);
        assert_eq!(link.on(Fact::CallLate, 10), Some(Action::Fresh));
        assert_eq!(link.on(Fact::CallLate, 20), Some(Action::Fresh));
        assert_eq!(link.kept().state, State::Slow);
        for now in 21..24 {
            assert_eq!(link.on(Fact::Beat, now), None);
        }
        assert_eq!(link.on(Fact::Steady, 24), None);
        assert_eq!(link.kept().state, State::Up);
        assert_eq!(link.on(Fact::Late, 50), None);
        assert_eq!(link.on(Fact::Silent, 80), Some(Action::Cut));
        assert_eq!(link.kept().state, State::Hung);
        assert_eq!(link.tick(85), Some(Action::Cut), "the cut is tried again");
        assert_eq!(link.on(Fact::Closed, 86), Some(Action::Dial));
        assert_eq!(link.kept().state, State::Reconnecting);
    }

    #[test]
    fn a_name_removed_and_run_again_between_two_looks_is_running_again_with_no_line() {
        let state = crate::temp_dir("flows-reborn").join("state.json");
        let info = |state: &str| {
            let t = json!({"name": "build", "labels": {}, "cwd": "/", "cmd": ["make"],
                "keep": false, "state": state, "exit": 0, "pid": null});
            vec![serde_json::from_value::<TerminalInfo>(t).unwrap()]
        };
        let mut runner = Runner::new(&state);
        let mut o = out(0);
        for (now, state) in [(0, "exited"), (2, "running")] {
            o.now = now;
            let seen =
                terminal::observe(&info(state), &BTreeMap::new(), None, &runner.terminal.seen);
            runner.terminal.observe(seen, &mut o);
            runner.tick(&mut o);
        }
        o.now = 10;
        runner.tick(&mut o);
        assert!(o.lines.is_empty(), "{:?}", o.lines);
        let build = &runner.terminal.subjects["build"].tracker;
        assert_eq!(build.state(), shed_proto::flow::Life::Running);
        assert_eq!(runner.terminal.report.fired.get("T27"), Some(&1));
    }
}
