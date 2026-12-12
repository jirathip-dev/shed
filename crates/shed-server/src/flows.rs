use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use shed_accounts::Store;
use shed_proto::flow::{
    Flow, FlowReport, Mode, Step, Table, Tracker, Within, account::Account, key::Key, link::Link,
    terminal::Terminal,
};

use crate::call::blocking;
use crate::links::Links;
use crate::{Shared, lock};

pub(crate) mod account;
pub(crate) mod key;
pub(crate) mod link;
pub(crate) mod machine;
mod shadow;
pub(crate) mod terminal;

pub(crate) use shadow::report;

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

    pub(crate) fn state(&self) -> T::State {
        lock(&self.tracker).state()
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

fn reports(registry: &Shared, links: &Links) -> Vec<FlowReport> {
    let terminal = lock(registry).flow();
    vec![
        terminal,
        links.flow(),
        links.machines.flow(),
        account::report(),
        key::report(),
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
    let kept = shadow::counts(&state);
    links.resume(&fresh::<Link>(&kept, Mode::Drive));
    *lock(&lock(&registry).life) = fresh::<Terminal>(&kept, Mode::Drive);
    account::resume(&fresh::<Account>(&kept, Mode::Drive));
    key::resume(&fresh::<Key>(&kept, Mode::Drive), &state);
    for n in 0u64.. {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let now = shed_core::clock::unix_now();
        links.tick(now);
        terminal::drive(&registry, now, n % 2 == 0).await;
        machine::tick(&links, &registry, now, n % 60 == 0);
        key::tick(&state, now);
        key::act(&registry, &links).await;
        account::tick(now);
        account::act(&registry, &links).await;
        if n % 60 == 0 {
            accounts(&registry).await;
            let (file, counts) = (state.clone(), reports(&registry, &links));
            blocking(move || shadow::write(&file, &counts).ok())
                .await
                .ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
