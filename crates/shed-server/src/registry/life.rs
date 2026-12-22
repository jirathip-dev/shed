use super::{Entry, Registry, exit::exit_code, family::note, io::to_reported, not_found};
use crate::flows::{Driven, wire};
use shed_core::Terminal;
use shed_core::runner::ExitStatus;
use shed_proto::flow::FlowReport;
use shed_proto::flow::terminal::{Action, Fact, Terminal as Table};
use shed_proto::flow::{FlowName, Life, Owner, Step, Table as _};
use shed_proto::{ErrorCode, EventKind, RpcError, TerminalInfo};
use std::io::Write as _;
use std::sync::Arc;

fn live(state: Life) -> bool {
    matches!(
        state,
        Life::Starting | Life::Running | Life::Asleep | Life::Done
    )
}

fn reported(state: Option<&str>) -> Fact {
    match state {
        Some("done") => Fact::Done,
        Some("hibernated") => Fact::Slept,
        _ => Fact::Working,
    }
}

pub(super) fn report_fact(was: Option<&str>, now: Option<&str>) -> Option<Fact> {
    (was != now).then(|| reported(now))
}

fn refusal(code: ErrorCode, info: &TerminalInfo) -> RpcError {
    let state = wire(info.flow.state);
    let detail = format!("{} is {state} (run {})", info.name, info.id);
    let data = serde_json::json!({"id": info.id, "flow": info.flow});
    RpcError::new(code, detail).with_data(data)
}

fn gave_up_event(info: &TerminalInfo, why: &str, row: &str) -> EventKind {
    let shed = Table::ROWS.iter().find(|r| r.id == row);
    let shed = shed
        .and_then(|r| r.clock)
        .is_some_and(|c| c.owner == Owner::Shed);
    EventKind::Stuck {
        flow: FlowName::Terminal,
        id: info.id.clone(),
        state: wire(info.flow.state),
        row: row.to_owned(),
        why: why.to_owned(),
        tries: if shed { 3 } else { 0 },
    }
}

impl Entry {
    pub(super) fn life(&self) -> Life {
        self.flow.state()
    }

    pub(super) fn live(&self) -> bool {
        live(self.life())
    }

    fn moved(&mut self, step: &Step<Table>, fact: &str) -> Option<EventKind> {
        self.info.flow = self.flow.kept();
        if step.to == step.from {
            return None;
        }
        Some(EventKind::Flow {
            flow: FlowName::Terminal,
            id: self.info.id.clone(),
            from: wire(step.from),
            to: wire(step.to),
            fact: fact.to_owned(),
            row: step.row.id.to_owned(),
        })
    }
}

impl Registry {
    pub(crate) fn flow(&self) -> FlowReport {
        let subjects = u64::try_from(self.entries.len()).unwrap_or(u64::MAX);
        let flow = crate::lock(&self.life).clone();
        FlowReport { subjects, ..flow }
    }

    pub(super) fn by_state(&self) -> std::collections::BTreeMap<String, u64> {
        let mut counts = std::collections::BTreeMap::new();
        for e in self.entries.values() {
            *counts.entry(wire(e.life())).or_default() += 1;
        }
        counts
    }

    pub(super) fn driven(&self, now: u64) -> Driven<Table> {
        Driven::new(&self.life, now)
    }

    pub(super) fn run_id(&mut self, id: Option<String>) -> String {
        self.runs = self.runs.wrapping_add(1);
        id.unwrap_or_else(|| format!("{:x}{:04x}", shed_core::clock::unix_now(), self.runs))
    }

    pub(crate) fn fact(&mut self, name: &str, fact: Fact) -> Result<Option<Action>, RpcError> {
        let now = shed_core::clock::unix_now();
        let Some(entry) = self.entries.get_mut(name) else {
            let step = self.driven(now).step(fact, now);
            return step
                .refuse
                .map_or(Ok(step.run), |c| Err(RpcError::new(c, name)));
        };
        let (step, leader) = (entry.flow.step(fact, now), entry.leader);
        if let Some(code) = step.refuse {
            return Err(refusal(code, &entry.info));
        }
        if let Some(kind) = entry.moved(&step, &crate::flows::name(fact, '_')) {
            self.events.emit(&entry.info, kind);
            self.save();
        }
        if step.run == Some(Action::EndTree) && fact != Fact::Kill {
            self.acts.push((name.to_owned(), leader, Action::EndTree));
        }
        Ok(step.run)
    }

    pub(super) fn input(&mut self, name: &str) -> Result<Arc<Terminal>, RpcError> {
        let live = self.live(name).map(Arc::clone);
        self.fact(name, Fact::Input)?;
        live
    }

    pub(crate) fn kill(&mut self, name: &str) -> Result<Option<Arc<Terminal>>, RpcError> {
        self.refresh()?;
        let ends = self.fact(name, Fact::Kill)? == Some(Action::EndTree);
        let entry = self.entries.get_mut(name).ok_or_else(|| not_found(name))?;
        entry.killing |= ends;
        Ok(entry.term.clone().filter(|_| ends))
    }

    pub(crate) fn ended(&mut self, name: &str, term: &Arc<Terminal>, status: ExitStatus) {
        let Some(entry) = self.entries.get_mut(name) else {
            return;
        };
        if !entry.live() || !entry.term.as_ref().is_some_and(|t| Arc::ptr_eq(t, term)) {
            return;
        }
        let code = exit_code(status);
        (entry.info.exit, entry.info.pid, entry.resources) = (code, None, None);
        entry.info.reported = term.report().map(to_reported);
        entry.info.records = term.records().into_iter().map(to_reported).collect();
        let (kind, what) = match code {
            _ if entry.killing => (EventKind::Killed, "killed".to_owned()),
            Some(n) => (EventKind::Exited { code }, format!("exited {n}")),
            None => (EventKind::Exited { code }, "exited".to_owned()),
        };
        let told = note(&entry.info, &what);
        self.ends(name, Fact::Exit);
        if let Some(entry) = self.entries.get(name) {
            self.events.emit(&entry.info, kind);
        }
        self.deliver(told.into_iter().collect());
        self.save();
    }

    pub(super) fn lost(&mut self, name: &str) {
        let Some(entry) = self.entries.get_mut(name) else {
            return;
        };
        (entry.info.exit, entry.info.pid) = (None, None);
        if let Some(pid) = self.ends(name, Fact::Lost) {
            writeln!(
                std::io::stderr(),
                "shed serve: ending terminal {name}'s process group {pid}, left running by the last server"
            )
            .ok();
        }
    }

    fn ends(&mut self, name: &str, fact: Fact) -> Option<i32> {
        let leader = self.entries.get(name).and_then(|e| e.leader);
        let left = crate::flows::terminal::left(leader);
        let queued = self.acts.len();
        self.fact(name, fact).ok();
        if !left {
            for act in self.acts.iter_mut().skip(queued) {
                act.1 = None;
            }
            self.fact(name, Fact::Empty).ok();
        }
        leader.filter(|_| left)
    }

    pub(crate) fn tick(&mut self, now: u64) -> Vec<Box<dyn FnOnce() + Send>> {
        let mut stuck = Vec::new();
        for (name, entry) in &mut self.entries {
            let Some(step) = entry.flow.ticked(now) else {
                continue;
            };
            self.acts
                .extend(step.run.map(|run| (name.clone(), entry.leader, run)));
            entry.info.flow = entry.flow.kept();
            if let (Some(why), Some(gave_up)) = (step.stuck, &entry.info.flow.stuck) {
                stuck.push((name.clone(), gave_up_event(&entry.info, why, &gave_up.row)));
            }
        }
        for (name, kind) in stuck {
            if let Some(entry) = self.entries.get(&name) {
                self.events.emit(&entry.info, kind);
            }
            self.save();
        }
        self.expire(now)
    }

    fn expire(&mut self, now: u64) -> Vec<Box<dyn FnOnce() + Send>> {
        let after = crate::config::prune_after();
        let old =
            |e: &Entry| e.life() == Life::Gone && now.saturating_sub(e.info.flow.since) >= after;
        let names: Vec<String> = (self.entries.iter())
            .filter(|(_, e)| old(e))
            .map(|(n, _)| n.clone())
            .collect();
        let mut cleared: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
        for name in names {
            if self.fact(&name, Fact::Expired) == Ok(Some(Action::Clear))
                && let Some((_, _, clear)) = self.clear(&name)
            {
                cleared.push(Box::new(clear));
            }
        }
        cleared
    }

    pub(crate) fn acts(&mut self) -> Vec<(Option<i32>, Vec<String>, Action)> {
        let acts = std::mem::take(&mut self.acts);
        let one = |(name, leader, action): (String, Option<i32>, Action)| {
            (leader, self.orphans(&name), action)
        };
        acts.into_iter().map(one).collect()
    }

    pub(crate) fn exited(&self) -> Vec<(String, String, Option<i32>)> {
        let exited = self.entries.values().filter(|e| e.life() == Life::Exited);
        exited
            .map(|e| (e.info.name.clone(), e.info.id.clone(), e.leader))
            .collect()
    }

    pub(crate) fn empty(&mut self, name: &str, id: &str) {
        if self.entries.get(name).is_some_and(|e| e.info.id == id) {
            self.fact(name, Fact::Empty).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{dir, sleeper};
    use crate::registry::{GRACE, Registry};
    use shed_core::Report;
    use shed_proto::{Event, EventsParams, LsParams, SendParams};
    use std::path::Path;
    use std::time::Duration;

    fn registry(name: &str) -> Registry {
        let path = dir(name).join("state.json");
        Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap()
    }

    fn report(term: &Terminal, state: &str) {
        term.set_report(Report {
            state: state.to_owned(),
            ..Report::default()
        });
    }

    fn moves(events: Vec<Event>) -> Vec<(String, String, String)> {
        let moved = events.into_iter().filter_map(|e| match e.kind {
            EventKind::Flow { from, to, row, .. } => Some((from, to, row)),
            _ => None,
        });
        moved.collect()
    }

    fn run(
        reg: &mut Registry,
        name: &str,
        id: Option<&str>,
        replace: bool,
    ) -> Result<TerminalInfo, RpcError> {
        let p = serde_json::json!({"name": name, "id": id, "replace": replace, "cwd": "/", "cmd": ["sleep", "100"]});
        reg.run(serde_json::from_value(p).unwrap(), "test")
    }

    #[test]
    fn a_report_moves_the_flow_and_input_to_a_done_terminal_runs_it_again() {
        let mut reg = registry("life-input");
        let mut seen = reg.events.subscribe(EventsParams::default());
        let term = sleeper(&mut reg, "lane");
        assert_eq!(reg.get("lane").unwrap().flow.state, Life::Running);
        report(&term, "done");
        reg.refresh().unwrap();
        assert_eq!(reg.get("lane").unwrap().flow.state, Life::Done);
        let send = SendParams {
            name: "lane".into(),
            text: "next".into(),
            ..SendParams::default()
        };
        reg.send(send).unwrap();
        let info = reg.get("lane").unwrap();
        assert_eq!(
            (info.flow.state, info.flow.row.as_str()),
            (Life::Running, "T19")
        );
        report(&term, "working");
        reg.refresh().unwrap();
        report(&term, "done");
        reg.refresh().unwrap();
        term.set_report(Report {
            state: "clear".to_owned(),
            ..Report::default()
        });
        reg.refresh().unwrap();
        assert_eq!(
            reg.get("lane").unwrap().flow.state,
            Life::Running,
            "a cleared report is working"
        );
        let row = |s: &str, t: &str, r: &str| (s.to_owned(), t.to_owned(), r.to_owned());
        assert_eq!(
            moves(seen.events()),
            [
                row("free", "starting", "T1"),
                row("starting", "running", "T4"),
                row("running", "done", "T16"),
                row("done", "running", "T19"),
                row("running", "done", "T16"),
                row("done", "running", "T20"),
            ]
        );
        term.kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn a_killed_terminal_removed_at_once_frees_its_name_and_counts_by_state() {
        let mut reg = registry("life-kill");
        let term = sleeper(&mut reg, "build");
        sleeper(&mut reg, "other");
        assert_eq!(
            reg.kill("build").unwrap().map(|t| t.pid()),
            Some(term.pid())
        );
        let status = term.kill(GRACE).unwrap();
        reg.ended("build", &term, status);
        let info = reg.get("build").unwrap();
        assert_eq!(
            (info.flow.state, info.flow.row.as_str()),
            (Life::Gone, "T26")
        );
        assert_eq!(
            reg.acts(),
            vec![(None, Vec::new(), Action::EndTree)],
            "an ended tree is not ended again"
        );
        let counts = reg.by_state();
        assert_eq!(
            (counts.get("gone"), counts.get("running")),
            (Some(&1), Some(&1))
        );
        let (gone, clear) = reg.rm("build").unwrap();
        clear();
        assert_eq!(gone.flow.state, Life::Free);
        assert!(reg.get("build").is_err());
        let Err(still) = reg.rm("other") else {
            panic!("a running terminal is not removed");
        };
        assert_eq!(still.data.unwrap()["flow"]["state"], "running");
        let fired = reg.flow().fired;
        assert_eq!(
            (fired.get("T10"), fired.get("T34"), fired.get("T12")),
            (Some(&1), Some(&1), Some(&1))
        );
        let other = Arc::clone(reg.live("other").unwrap());
        other.kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn a_name_is_held_until_replace_and_the_same_id_answers_the_same_run() {
        let mut reg = registry("life-replace");
        let first = run(&mut reg, "t1", Some("one"), false).unwrap();
        assert_eq!(first.id, "one");
        let again = run(&mut reg, "t1", Some("one"), true).unwrap();
        assert_eq!((again.id, again.pid), ("one".to_owned(), first.pid));
        let live = run(&mut reg, "t1", Some("two"), true).unwrap_err();
        assert_eq!(live.code, ErrorCode::NameTaken.code());
        assert_eq!(live.data.unwrap()["id"], "one");
        let term = Arc::clone(reg.live("t1").unwrap());
        reg.kill("t1").unwrap();
        let status = term.kill(GRACE).unwrap();
        reg.ended("t1", &term, status);
        let held = run(&mut reg, "t1", Some("two"), false).unwrap_err();
        assert!(held.message.contains("t1 is gone (run one)"), "{held}");
        let taken = run(&mut reg, "t1", Some("two"), true).unwrap();
        assert_eq!(
            (taken.id.as_str(), taken.flow.state),
            ("two", Life::Running)
        );
        assert_eq!(reg.ls(&LsParams::default()).len(), 1);
        assert_eq!(reg.flow().fired.get("T35"), Some(&1));
        Arc::clone(reg.live("t1").unwrap()).kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn a_program_that_leaves_a_child_stays_exited_then_is_stuck_after_two_retries() {
        let mut reg = registry("life-stuck");
        let mut seen = reg.events.subscribe(EventsParams::default());
        let cmd = ["sh", "-c", "trap '' HUP; sleep 60 & exit 3"];
        let p = serde_json::json!({"name": "left", "cwd": "/", "cmd": cmd});
        reg.run(serde_json::from_value(p).unwrap(), "test").unwrap();
        let term = Arc::clone(reg.live("left").unwrap());
        let deadline = shed_core::clock::now() + Duration::from_secs(10);
        term.wait_until(|_| false, Some(deadline)).await.unwrap();
        reg.refresh().unwrap();
        let since = reg.get("left").unwrap().flow.since;
        assert_eq!(reg.acts().len(), 1);
        for later in [10, 20] {
            assert!(reg.tick(since + later).is_empty());
            assert_eq!(reg.acts().len(), 1, "end-tree is tried again at {later} s");
        }
        reg.tick(since + 30);
        let info = reg.get("left").unwrap();
        let stuck = info.flow.stuck.unwrap();
        assert_eq!(
            (info.flow.state, stuck.why.as_str(), stuck.row.as_str()),
            (Life::Exited, "tree-left", "T9")
        );
        let gave_up = seen.events().into_iter().find_map(|e| match e.kind {
            EventKind::Stuck { why, tries, .. } => Some((why, tries)),
            _ => None,
        });
        assert_eq!(gave_up, Some(("tree-left".to_owned(), 3)));
        crate::flows::terminal::clear(Some(term.pid()));
        reg.empty("left", &info.id);
        assert_eq!(reg.get("left").unwrap().flow.state, Life::Gone);
    }
}

#[cfg(kani)]
mod laws {
    use super::{live, report_fact};
    use shed_proto::flow::Life;
    use shed_proto::flow::terminal::Fact;

    #[kani::proof]
    #[kani::unwind(12)]
    fn live_partitions_life_and_report_fact_tracks_state_changes() {
        let all = [
            Life::Free,
            Life::Starting,
            Life::Running,
            Life::Asleep,
            Life::Done,
            Life::Exited,
            Life::Gone,
        ];
        let state = all[kani::any_where(|i: &usize| *i < 7)];
        let is_live = live(state);
        assert_eq!(
            is_live,
            !matches!(state, Life::Free | Life::Exited | Life::Gone)
        );
        let choices: [Option<&str>; 5] = [
            None,
            Some("done"),
            Some("hibernated"),
            Some("working"),
            Some("clear"),
        ];
        let was = choices[kani::any_where(|i: &usize| *i < 5)];
        let now = choices[kani::any_where(|i: &usize| *i < 5)];
        let fact = report_fact(was, now);
        if was == now {
            assert_eq!(fact, None);
        } else {
            let expected = match now {
                Some("done") => Fact::Done,
                Some("hibernated") => Fact::Slept,
                _ => Fact::Working,
            };
            assert_eq!(fact, Some(expected));
        }
    }
}
