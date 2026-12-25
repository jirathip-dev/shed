use super::guard::Guard;
use crate::events::Events;
use crate::flows::{Driven, name, wire};
use crate::input::Draft;
use shed_core::Terminal;
use shed_proto::flow::terminal::{Action, Fact, Terminal as Table};
use shed_proto::flow::{FlowName, FlowReport, Owner, Step, Table as _};
use shed_proto::{EventKind, PROTOCOL, Parent, Reported, Resources, TerminalInfo};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod emit;
mod save;

pub(super) use save::{Held, StateFile, write_state};
pub(crate) use save::{answering, keep_saved};

pub(super) struct Entry {
    held: Held,
    flow: Driven<Table>,
    pub(super) term: Option<Arc<Terminal>>,
    pub(super) draft: Arc<Draft>,
    pub(super) killing: bool,
    pub(super) resources: Option<Resources>,
    pub(super) emitted: Option<Resources>,
    pub(super) agent: Option<BTreeSet<i32>>,
    pub(super) sampled: (Instant, Duration),
    pub(super) started: Option<Instant>,
    pub(super) prompted: Option<Instant>,
    pub(super) guard: Guard,
    pub(super) seen_changes: Option<u64>,
}

impl Deref for Entry {
    type Target = Held;

    fn deref(&self) -> &Held {
        &self.held
    }
}

impl Entry {
    pub(super) fn new(
        mut held: Held,
        term: Option<Arc<Terminal>>,
        life: &Arc<Mutex<FlowReport>>,
    ) -> Self {
        held.info.pid = term.as_ref().map(|t| t.pid());
        held.leader = held.info.pid.or(held.leader);
        let usage = held.info.session.as_mut().and_then(|s| s.usage.as_mut());
        shed_host::older::unzero(usage);
        Self {
            flow: Driven::resume(life, &held.info.flow),
            held,
            term,
            draft: Arc::default(),
            killing: false,
            resources: None,
            emitted: None,
            agent: None,
            sampled: (shed_core::clock::now(), Duration::ZERO),
            started: None,
            prompted: None,
            guard: Guard::default(),
            seen_changes: None,
        }
    }
}

impl Held {
    pub(super) fn new(info: TerminalInfo, tools: Option<shed_proto::Tools>) -> Self {
        Self {
            state: None,
            leader: None,
            recipe: None,
            was: None,
            notes: Vec::new(),
            speaks: info.acp.is_some().then_some(PROTOCOL),
            tools,
            unstamped: false,
            file_at: None,
            info,
        }
    }
}

pub(super) enum Change {
    Labels(BTreeMap<String, String>),
    Reported(Option<Reported>, Vec<Reported>),
    Ended(Option<i32>, Option<Reported>, Vec<Reported>),
    Lost,
    Shell(Arc<Terminal>, Vec<String>, String),
    Taken {
        name: String,
        id: String,
        labels: BTreeMap<String, String>,
        parent: Option<Parent>,
        source: String,
    },
    Spare(String),
    Auto,
    Note(String),
    Told,
    Unstamped(bool),
    FileAt(Option<u64>),
    Emit(EventKind, bool),
}

#[derive(Default)]
pub(crate) struct Log {
    pub(crate) events: Events,
    pub(crate) saver: save::Saver,
}

impl Log {
    pub(super) fn append(&mut self, entry: &mut Entry, change: Change) -> Option<emit::After> {
        let held = &mut entry.held;
        let info = &mut held.info;
        let mut told = None;
        match change {
            Change::Emit(mut kind, replay) => {
                let (save, after) = emit::note(entry, &mut kind, replay, shed_core::clock::now());
                self.events.emit_as(&entry.info, kind, replay);
                if save {
                    self.saver.changed(false);
                }
                return after;
            }
            Change::Labels(labels) => {
                info.labels = labels;
                told = Some(EventKind::Labels);
            }
            Change::Reported(reported, records) => {
                let own = reported
                    .iter()
                    .filter(|r| info.reported.as_ref() != Some(*r));
                let news = records.iter().filter(|r| !info.records.contains(r));
                for r in own.chain(news) {
                    self.events
                        .emit(info, EventKind::State(Box::new(r.clone())));
                }
                if (&info.reported, &info.records) == (&reported, &records) {
                    return None;
                }
                (info.reported, info.records) = (reported, records);
            }
            Change::Ended(code, reported, records) => {
                (info.exit, info.pid, entry.resources) = (code, None, None);
                (info.reported, info.records) = (reported, records);
            }
            Change::Lost => (info.exit, info.pid) = (None, None),
            Change::Shell(term, cmd, id) => {
                (held.leader, info.pid) = (Some(term.pid()), Some(term.pid()));
                (info.cmd, info.exit, info.id) = (cmd, None, id);
                entry.term = Some(term);
                told = Some(EventKind::Started);
            }
            Change::Taken {
                name,
                id,
                labels,
                parent,
                source,
            } => {
                held.was = Some(std::mem::replace(&mut info.name, name));
                (info.id, info.labels, info.parent) = (id, labels, parent);
                (held.recipe, info.source) = (None, Some(source));
                if let Some(session) = &mut info.session {
                    session.ready_ms = Some(0);
                }
                told = Some(EventKind::Started);
            }
            Change::Spare(recipe) => held.recipe = Some(recipe),
            Change::Auto => info.auto = true,
            Change::Note(note) => held.notes.push(note),
            Change::Told => held.notes.clear(),
            Change::Unstamped(late) if held.unstamped == late => return None,
            Change::Unstamped(late) => held.unstamped = late,
            Change::FileAt(at) => held.file_at = at,
        }
        if let Some(kind) = told {
            self.events.emit(&entry.info, kind);
        }
        self.saver.changed(false);
        None
    }

    pub(super) fn step(&mut self, entry: &mut Entry, fact: Fact, now: u64) -> Step<Table> {
        let step = entry.flow.step(fact, now);
        self.stepped(entry, &step, &name(fact, '_'));
        step
    }

    pub(super) fn tick(&mut self, entry: &mut Entry, now: u64) -> Option<Action> {
        let step = entry.flow.ticked(now)?;
        self.stepped(entry, &step, &name(Table::GAVE_UP, '_'));
        step.run
    }

    fn stepped(&mut self, entry: &mut Entry, step: &Step<Table>, fact: &str) {
        let info = &mut entry.held.info;
        info.flow = entry.flow.kept();
        let kind = if step.to != step.from {
            EventKind::Flow {
                flow: FlowName::Terminal,
                id: info.id.clone(),
                from: wire(step.from),
                to: wire(step.to),
                fact: fact.to_owned(),
                row: step.row.id.to_owned(),
            }
        } else if let (Some(why), Some(gave_up)) = (step.stuck, &info.flow.stuck) {
            gave_up_event(info, why, &gave_up.row)
        } else {
            return;
        };
        self.events.emit(info, kind);
        self.saver.changed(false);
    }
}

fn gave_up_event(info: &TerminalInfo, why: &str, row: &str) -> EventKind {
    let row_clock = (Table::ROWS.iter().find(|r| r.id == row)).and_then(|r| r.clock);
    let shed = row_clock.is_some_and(|c| c.owner == Owner::Shed);
    EventKind::Stuck {
        flow: FlowName::Terminal,
        id: info.id.clone(),
        state: wire(info.flow.state),
        row: row.to_owned(),
        why: why.to_owned(),
        tries: if shed { 3 } else { 0 },
    }
}
