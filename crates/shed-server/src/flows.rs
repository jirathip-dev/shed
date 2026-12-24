use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use shed_accounts::Store;
use shed_proto::BUILD;
use shed_proto::flow::{
    Flow, FlowReport, Mode, Report, Step, Table, Tracker, Within, account::Account, key::Key,
    link::Link, machine::Machine, terminal::Terminal,
};

use crate::call::blocking;
use crate::links::Links;
use crate::{Shared, lock};

pub(crate) mod account;
pub(crate) mod key;
pub(crate) mod link;
pub(crate) mod machine;
pub(crate) mod terminal;

const WEEK: u64 = 7 * 86_400;

fn counts_file(state: &Path) -> PathBuf {
    state.with_file_name("flow-counts.json")
}

fn open(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.create(true).write(true).mode(0o600);
    options.truncate(true).open(path)
}

pub(super) fn counts(state: &Path) -> Vec<FlowReport> {
    let kept = fs::read(counts_file(state)).ok();
    kept.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    open(&tmp)?.write_all(bytes)?;
    fs::rename(&tmp, path)
}

fn write(state: &Path, counts: &[FlowReport]) -> io::Result<()> {
    write_atomic(&counts_file(state), &serde_json::to_vec(counts)?)
}

pub(crate) fn report(state: &Path, since: Option<u64>, now: u64) -> Report {
    let since = since.unwrap_or(now.saturating_sub(WEEK));
    let kept = counts(state);
    let flows = vec![
        fresh::<Terminal>(&kept, Mode::Drive),
        fresh::<Link>(&kept, Mode::Drive),
        fresh::<Machine>(&kept, Mode::Drive),
        account::held().report(),
        fresh::<Key>(&kept, Mode::Drive),
    ];
    Report {
        build: BUILD.to_owned(),
        since,
        flows,
    }
}

pub(crate) fn name(debug: impl Debug, sep: char) -> String {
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

    pub(crate) fn step(&self, fact: T::Fact, now: u64) -> Step<T> {
        let step = lock(&self.tracker).on(fact, now);
        count(&mut lock(&self.report), &step, &name(fact, '_'));
        step
    }

    pub(crate) fn on(&self, fact: T::Fact, now: u64) -> Option<T::Action> {
        let step = self.step(fact, now);
        let every = step
            .row
            .clock
            .is_some_and(|c| matches!(c.within, Within::Every(_)));
        step.run.filter(|_| step.to != step.from || !every)
    }

    pub(crate) fn ticked(&self, now: u64) -> Option<Step<T>> {
        let step = lock(&self.tracker).tick(now)?;
        if step.stuck.is_some() {
            count(&mut lock(&self.report), &step, &name(T::GAVE_UP, '_'));
        }
        Some(step)
    }

    pub(crate) fn tick(&self, now: u64) -> Option<T::Action> {
        self.ticked(now)?.run
    }
}

pub(crate) fn driven<T: Table>() -> Arc<Mutex<FlowReport>> {
    Arc::new(Mutex::new(fresh::<T>(&[], Mode::Drive)))
}

pub(crate) fn placed<S>(state: S, since: u64) -> Flow<S> {
    Flow {
        state,
        since,
        row: String::new(),
        stuck: None,
    }
}

pub(crate) fn tally(report: &Mutex<FlowReport>, subjects: usize) -> FlowReport {
    FlowReport {
        subjects: u64::try_from(subjects).unwrap_or(u64::MAX),
        ..lock(report).clone()
    }
}

pub(crate) struct Fold<T: Table> {
    report: Arc<Mutex<FlowReport>>,
    held: Mutex<BTreeMap<String, Arc<Driven<T>>>>,
    owed: Mutex<Vec<(String, T::Action)>>,
}

impl<T: Table> Default for Fold<T> {
    fn default() -> Self {
        Self {
            report: driven::<T>(),
            held: Mutex::default(),
            owed: Mutex::default(),
        }
    }
}

impl<T: Table> Fold<T> {
    fn subject(&self, id: &str, start: impl FnOnce() -> Flow<T::State>) -> Arc<Driven<T>> {
        let mut held = lock(&self.held);
        let new = || Arc::new(Driven::resume(&self.report, &start()));
        Arc::clone(held.entry(id.to_owned()).or_insert_with(new))
    }

    fn on(&self, id: &str, driven: &Driven<T>, fact: T::Fact, now: u64) {
        let owed = driven.on(fact, now).map(|action| (id.to_owned(), action));
        lock(&self.owed).extend(owed);
    }

    fn tick(&self, now: u64, gave_up: impl Fn(&str, &Driven<T>)) {
        let held = lock(&self.held).clone();
        for (id, driven) in held {
            let Some(step) = driven.ticked(now) else {
                continue;
            };
            if step.stuck.is_some() {
                gave_up(&id, &driven);
            }
            lock(&self.owed).extend(step.run.map(|action| (id, action)));
        }
    }

    fn owed(&self) -> Vec<(String, T::Action)> {
        std::mem::take(&mut *lock(&self.owed))
    }

    fn resume(&self, kept: &FlowReport) {
        *lock(&self.report) = kept.clone();
    }

    fn report(&self) -> FlowReport {
        tally(&self.report, lock(&self.held).len())
    }
}

fn reports(registry: &Shared, links: &Links) -> Vec<FlowReport> {
    let terminal = lock(registry).flow();
    vec![
        terminal,
        links.flow(),
        links.machines.flow(),
        account::held().report(),
        key::held().report(),
    ]
}

async fn accounts(registry: &Shared) {
    let state = lock(registry).path.clone();
    let dir = lock(registry).providers.clone();
    let read = move || {
        let store = Store::beside(&state);
        let records = crate::accounts::records_in(&dir).into_iter();
        records.map(|r| (store.ls(&r), r)).collect::<Vec<_>>()
    };
    let Ok(accounts) = blocking(read).await else {
        return;
    };
    let reg = lock(registry);
    for (all, record) in accounts {
        crate::accounts::flowed(&reg, &record, all);
    }
}

pub(crate) async fn run(registry: Shared, links: Arc<Links>) {
    let state = lock(&registry).path.clone();
    let kept = counts(&state);
    links.resume(&fresh::<Link>(&kept, Mode::Drive));
    *lock(&lock(&registry).life) = fresh::<Terminal>(&kept, Mode::Drive);
    account::held().resume(&fresh::<Account>(&kept, Mode::Drive));
    key::resume(&fresh::<Key>(&kept, Mode::Drive), &state);
    for n in 0u64.. {
        shed_core::clock::rest(Duration::from_secs(1)).await;
        let now = shed_core::clock::unix_now();
        links.tick(now);
        terminal::drive(&registry, now, n % 2 == 0).await;
        machine::tick(&links, &registry, now, n % 60 == 0);
        key::tick(&state, now);
        key::act(&registry, &links).await;
        account::held().tick(now, |_, _| {});
        account::act(&registry, &links).await;
        if n % 60 == 0 {
            accounts(&registry).await;
            let (file, counts) = (state.clone(), reports(&registry, &links));
            blocking(move || write(&file, &counts).ok()).await.ok();
        }
    }
}

#[cfg(test)]
mod props {
    use proptest::collection::vec;
    use proptest::prelude::*;

    use shed_proto::flow::account::State as A;
    use shed_proto::flow::link::State as L;
    use shed_proto::flow::machine::State as M;
    use shed_proto::flow::terminal::State as S;
    use shed_proto::flow::{self, Step, Stuck, Tracker};

    use super::*;

    type Steps = Vec<(Option<prop::sample::Index>, u64)>;

    fn steps() -> impl Strategy<Value = Steps> {
        let fact = proptest::option::weighted(0.6, any::<prop::sample::Index>());
        let gap = prop_oneof![9 => 0_u64..400, 1 => 0..=u64::MAX / 4];
        vec((fact, gap), 0..60)
    }

    fn walk<T: Table>(steps: &Steps) -> Result<(), TestCaseError> {
        let report = driven::<T>();
        let mut flow = Driven::<T>::new(&report, 0);
        let (mut now, mut fed) = (0_u64, Vec::new());
        let (mut fired, mut unexpected, mut stuck) = (0_u64, 0_u64, 0_u64);
        for (fact, gap) in steps {
            now = now.saturating_add(*gap);
            let from = flow.kept().state;
            let step = if let Some(at) = fact {
                let fact = T::FACTS[at.index(T::FACTS.len())];
                fed.push(name(fact, '_'));
                Some(flow.step(fact, now))
            } else {
                flow.ticked(now)
            };
            if let Some(step) = &step {
                prop_assert_eq!(step.from, from);
                let counted = fact.is_some() || step.stuck.is_some();
                fired += u64::from(counted);
                unexpected += u64::from(counted && step.unexpected);
                stuck += u64::from(step.stuck.is_some());
            }
            let kept = flow.kept();
            prop_assert_eq!(step.map_or(from, |s| s.to), kept.state);
            prop_assert!(kept.since <= now);
            prop_assert!(
                kept.stuck
                    .is_none_or(|s| s.since <= now && s.since >= kept.since)
            );
            let again = Driven::<T>::resume(&report, &flow.kept());
            prop_assert_eq!(again.kept(), flow.kept());
            if gap % 7 == 0 {
                flow = again;
            }
        }
        let report = lock(&report);
        let sum = |map: &BTreeMap<String, u64>| map.values().sum::<u64>();
        prop_assert_eq!(sum(&report.fired), fired);
        prop_assert_eq!(sum(&report.unexpected), unexpected);
        prop_assert_eq!(sum(&report.stuck), stuck);
        for (row, times) in &report.unexpected {
            prop_assert_eq!(
                report.fired.get(row),
                Some(times),
                "a never row fires as nothing else"
            );
        }
        for fact in T::FACTS.iter().filter(|f| **f != T::GAVE_UP) {
            let fact = name(fact, '_');
            prop_assert_ne!(report.never_seen.contains(&fact), fed.contains(&fact));
        }
        Ok(())
    }

    fn resumes<T: Table>(states: &[T::State], now: u64) -> Result<(), TestCaseError> {
        for state in states {
            for fact in T::FACTS {
                let mut live = Tracker::<T>::new(now);
                let mut kept = live.kept();
                kept.state = *state;
                live = Tracker::resume(&kept);
                let step = live.on(*fact, now);
                if step.from == step.to {
                    continue;
                }
                let mut again = Tracker::<T>::resume(&live.kept());
                prop_assert_eq!(again.kept(), live.kept());
                prop_assert_eq!(again.due(), live.due(), "{:?} {:?}", state, fact);
                let soon = now.saturating_add(9_000).min(u64::MAX - 1);
                while let Some(due) = live.due().filter(|due| *due <= soon) {
                    let (a, b) = (again.tick(due), live.tick(due));
                    let ran = |s: &Step<T>| (s.row.id, s.from, s.to, s.run, s.stuck);
                    prop_assert_eq!(a.as_ref().map(ran), b.as_ref().map(ran));
                    prop_assert_eq!(again.kept(), live.kept());
                }
                let mut stuck = live.kept();
                stuck.stuck = Some(Stuck {
                    why: String::new(),
                    row: String::new(),
                    since: now,
                });
                prop_assert_eq!(Tracker::<T>::resume(&stuck).due(), None);
            }
        }
        Ok(())
    }

    proptest! {
        #[test]
        fn prop_a_report_counts_every_fact_and_every_give_up(steps in steps()) {
            walk::<Terminal>(&steps)?;
            walk::<Link>(&steps)?;
            walk::<Machine>(&steps)?;
            walk::<Account>(&steps)?;
            walk::<Key>(&steps)?;
            walk::<shed_proto::flow::drain::Drain>(&steps)?;
        }

    #[test]
    fn prop_a_resumed_subject_owes_what_it_owed(
        now in prop_oneof![any::<u64>(), Just(u64::MAX), Just(u64::MAX - 120)],
    ) {
        resumes::<flow::terminal::Terminal>(
            &[S::Free, S::Starting, S::Running, S::Asleep, S::Done, S::Exited, S::Gone],
            now,
        )?;
        resumes::<flow::link::Link>(&[L::Down, L::Reconnecting, L::Up, L::Slow, L::Hung], now)?;
        resumes::<flow::machine::Machine>(
            &[M::Removed, M::Added, M::Up, M::Offline, M::Draining, M::KeyChanged],
            now,
        )?;
        resumes::<flow::account::Account>(&[A::SignedOut, A::SignedIn, A::AtLimit, A::Switched], now)?;
        resumes::<flow::drain::Drain>(&[flow::drain::State::Serving, flow::drain::State::Draining], now)?;
        resumes::<flow::key::Key>(&[flow::key::State::Issued, flow::key::State::InUse, flow::key::State::Ended], now)?;
    }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    #[test]
    fn counts_are_replaced_whole_so_a_reader_of_the_old_file_never_sees_a_torn_one() {
        let state = crate::temp_dir("counts-atomic").join("state.json");
        let mut one = crate::links::Links::default().flow();
        one.subjects = 1;
        write(&state, std::slice::from_ref(&one)).unwrap();
        let mut old = fs::File::open(counts_file(&state)).unwrap();
        let mut two = one.clone();
        two.subjects = 2;
        write(&state, std::slice::from_ref(&two)).unwrap();
        let mut seen = Vec::new();
        old.read_to_end(&mut seen).unwrap();
        let seen: Vec<FlowReport> = serde_json::from_slice(&seen).unwrap();
        assert_eq!(seen, [one], "the old file was never rewritten in place");
        assert_eq!(counts(&state), [two]);
        assert!(!state.with_file_name("flow-counts.json.tmp").exists());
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
}
