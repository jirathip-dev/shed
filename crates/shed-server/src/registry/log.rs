use super::guard::Guard;
use crate::events::Events;
use crate::flows::{Driven, name, wire};
use crate::input::Draft;
use shed_core::Terminal;
use shed_host::lane::{Told, withdrawn};
use shed_proto::flow::terminal::{Action, Fact, Terminal as Table};
use shed_proto::flow::{FlowName, FlowReport, Owner, Step, Table as _};
use shed_proto::{EventKind, PROTOCOL, Parent, Reported, Resources, TerminalInfo};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::path::PathBuf;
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
    closed: BTreeSet<String>,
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
            closed: BTreeSet::new(),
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
            account_id: None,
            info,
        }
    }
}

pub(super) enum Change {
    Labels(BTreeMap<String, String>),
    Reported(Option<Reported>, Vec<Reported>),
    Ended(Option<i32>, Option<Reported>, Vec<Reported>),
    Lost,
    VmEnded,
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
    pub(super) state: PathBuf,
}

impl Log {
    pub(super) fn append(&mut self, entry: &mut Entry, change: Change) -> Option<emit::After> {
        if let Change::Emit(kind, false) = &change
            && emit::known(entry, kind)
        {
            return None;
        }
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
                self.unasked(info);
                self.vm_ended(info);
            }
            Change::Lost => {
                (info.exit, info.pid) = (None, None);
                self.unasked(info);
                self.vm_ended(info);
            }
            Change::VmEnded => {
                if !self.vm_ended(info) {
                    return None;
                }
            }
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

    fn vm_ended(&self, info: &mut TerminalInfo) -> bool {
        let on = crate::cloud::ended(info, &self.state);
        let news = on.is_some() && on != info.cloud;
        if news {
            info.cloud = on;
        }
        news
    }

    fn unasked(&mut self, info: &mut TerminalInfo) {
        let open = info.session.as_mut().map(|s| &mut s.questions);
        for question in open.map(std::mem::take).unwrap_or_default() {
            self.events.emit(info, withdrawn(question.id));
        }
    }

    pub(super) fn catch_up(&mut self, entry: &mut Entry, told: Option<Told>) {
        let Some(told) = told else {
            return;
        };
        let open: Vec<String> = told.open().iter().map(|q| q.id.clone()).collect();
        for form in told.forms {
            self.append(entry, Change::Emit(form, false));
        }
        let session = entry.info.session.as_ref();
        let listed = session.map_or(&[][..], |s| &s.questions);
        let gone = listed.iter().map(|q| q.id.clone());
        let gone: Vec<String> = gone.filter(|id| !open.contains(id)).collect();
        for id in gone {
            self.append(entry, Change::Emit(withdrawn(id), false));
        }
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

#[cfg(test)]
mod tests {
    use crate::registry::tests::{dir, sleeper};
    use crate::registry::{Change, GRACE, Registry};
    use serde_json::{Map, json};
    use shed_host::lane::{Told, withdrawn};
    use shed_proto::{AnswerAction, AnswerParams, EventKind, EventsParams};
    use std::path::Path;

    #[test]
    fn a_dead_lanes_open_form_is_closed_and_takes_no_answer() {
        let path = dir("answer").join("state.json");
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let term = sleeper(&mut registry, "lane");
        let answer = || AnswerParams {
            name: "lane".to_owned(),
            request: None,
            action: AnswerAction::Decline,
            content: Map::new(),
        };
        let why = |r: &Registry| r.answer(answer()).err().unwrap().message;
        assert_eq!(
            why(&registry),
            "INVALID_PARAMS: lane is not an ACP terminal"
        );
        let info = &mut registry.entries.get_mut("lane").unwrap().held.info;
        info.acp = Some("fake".to_owned());
        let session = json!({"id": "s", "questions": [{"id": "q1", "message": "m", "fields": []}]});
        info.session = Some(serde_json::from_value(session).unwrap());
        assert!(registry.answer(answer()).is_ok());
        let mut content = answer();
        content.content.insert("a".to_owned(), json!("secret"));
        let refused = registry.answer(content).err().unwrap().message;
        assert_eq!(refused, "INVALID_PARAMS: only accept takes content");

        let mut seen = registry.log.events.subscribe(EventsParams::default());
        let told = |forms| Told {
            forms,
            ..Told::default()
        };
        let asked = |id: &str| {
            let form = json!({"event": "question", "id": id, "message": "m", "fields": []});
            serde_json::from_value::<EventKind>(form).unwrap()
        };
        let entry = registry.entries.get_mut("lane").unwrap();
        let known = told(vec![asked("q1")]);
        registry.log.catch_up(entry, Some(known));
        assert_eq!(seen.events().len(), 0, "a form it knows is no news");
        let missed = vec![asked("q0"), withdrawn("q0".to_owned()), asked("q2")];
        registry.log.catch_up(entry, Some(told(missed.clone())));
        let news: Vec<_> = seen.events().into_iter().map(|e| e.kind).collect();
        assert_eq!(news, [&missed[..], &[withdrawn("q1".to_owned())]].concat());
        for form in missed {
            registry.log.append(entry, Change::Emit(form, false));
        }
        assert_eq!(seen.events().len(), 0, "told twice, emitted once");
        assert!(registry.answer(answer()).is_ok());
        registry.kill("lane").unwrap();
        let status = term.kill(GRACE).unwrap();
        registry.ended("lane", &term, status);
        let closed = withdrawn("q2".to_owned());
        assert!(seen.events().iter().any(|e| e.kind == closed));
        assert_eq!(
            why(&registry),
            "INVALID_PARAMS: lane: name the question; open: none"
        );
    }
}
