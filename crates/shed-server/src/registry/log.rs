use super::{family::note, guard::Guard, io::told, life::report_fact};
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

#[cfg(test)]
pub(super) use save::write_state;
pub(super) use save::{FILE_VERSION, Held, StateFile};
pub(crate) use save::{answering, keep_saved};

const NEWS: [&str; 4] = ["blocked", "waiting-approval", "rate-limited", "error"];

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
    due: Option<Fact>,
    said: Option<(String, String)>,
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
            due: None,
            said: None,
            closed: BTreeSet::new(),
        }
    }

    fn hears(&mut self, now: Option<&Reported>) {
        if !self.live() {
            return;
        }
        let ended = |t: &Arc<Terminal>| matches!(t.try_wait(), Ok(Some(_)));
        if self.term.as_ref().is_some_and(ended) {
            self.seen_changes = None;
        }
        let was = self.held.info.reported.as_ref();
        if was == now {
            return;
        }
        let state = |r: Option<&Reported>| r.map(|r| r.state.clone());
        let fact = report_fact(state(was).as_deref(), state(now).as_deref());
        self.due = fact.or(self.due);
        let Some(news) = now.filter(|r| NEWS.contains(&r.state.as_str())) else {
            return;
        };
        let what = [Some(&news.state), news.note.as_ref()]
            .into_iter()
            .flatten();
        let what: Vec<String> = what.cloned().collect();
        if let Some(note) = note(&self.held.info, &what.join(": ")) {
            self.held.owed.push(note.clone());
            self.said = Some(note);
        }
    }

    pub(super) fn said(&self, note: &(String, String)) -> bool {
        self.said.as_ref() == Some(note)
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
            owed: Vec::new(),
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
    Emit(EventKind, bool),
}

#[derive(Default)]
pub(crate) struct Log {
    pub(crate) events: Events,
    pub(crate) saver: save::Saver,
    pub(super) state: PathBuf,
}

impl Log {
    pub(super) fn set(&mut self, entry: &mut Entry, change: impl FnOnce(&mut Held)) {
        change(&mut entry.held);
        self.saver.changed(false);
    }

    pub(super) fn append(&mut self, entry: &mut Entry, change: Change) -> Option<emit::After> {
        if let Change::Emit(kind, false) = &change
            && emit::known(entry, kind)
        {
            return None;
        }
        if let Change::Reported(now, _) = &change {
            entry.hears(now.as_ref());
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
        }
        if let Some(kind) = told {
            self.events.emit(&entry.info, kind);
        }
        self.saver.changed(false);
        None
    }

    pub(super) fn hear(&mut self, entry: &mut Entry, term: &Terminal) {
        let (reported, records) = told(term);
        self.append(entry, Change::Reported(reported, records));
        self.step_due(entry);
    }

    pub(super) fn step_due(&mut self, entry: &mut Entry) {
        if let Some(fact) = entry.due {
            self.step(entry, fact, shed_core::clock::unix_now());
        }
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
        entry.due = None;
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
    use crate::registry::tests::{dir, saved, sleeper};
    use crate::registry::{Change, GRACE, Registry};
    use serde_json::{Map, Value, json};
    use shed_core::{History, Report, Size, Terminal, clock};
    use shed_host::lane::{Told, withdrawn};
    use shed_proto::flow::account::State;
    use shed_proto::{
        AnswerAction, AnswerParams, EmitParams, ErrorCode, Event, EventKind, EventsParams, Method,
        PROTOCOL, Request, RpcError,
    };
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::task::Poll;

    fn lane(registry: &mut Registry, name: &str) -> Arc<Terminal> {
        let term = sleeper(registry, name);
        let entry = registry.entries.get_mut(name).unwrap();
        entry.held.info.acp = Some("fake".to_owned());
        says(&term, "done");
        registry.refresh().unwrap();
        term
    }

    fn says(term: &Terminal, state: &str) {
        term.set_report(Report {
            state: state.to_owned(),
            ..Report::default()
        });
    }

    fn turn(name: &str) -> EmitParams {
        let turn = json!({"name": name, "event": "turn", "prompt": "go"});
        serde_json::from_value(turn).unwrap()
    }

    fn told_of(name: &str, events: Vec<Event>) -> Vec<String> {
        let ours = events.into_iter().filter(|e| e.name == name);
        let words = ours.map(|e| match e.kind {
            EventKind::State(r) => r.state,
            EventKind::Flow { row, .. } => row,
            kind => serde_json::to_value(kind).unwrap()["event"].to_string(),
        });
        words.collect()
    }

    #[tokio::test]
    async fn bug_1026_working_is_logged_before_the_turn_it_starts_whoever_is_quicker() {
        for lane_first in [true, false] {
            let path = dir(&format!("order-{lane_first}")).join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let term = lane(&mut registry, "lane");
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            let params = serde_json::from_value(json!({"name": "lane", "text": "go"})).unwrap();
            let sent = registry.send(params).unwrap();
            let registry = Arc::new(Mutex::new(registry));
            let mut write = std::pin::pin!(sent.write(&registry));
            let begun = std::future::poll_fn(|cx| Poll::Ready(write.as_mut().poll(cx))).await;
            if !lane_first {
                crate::lock(&registry).refresh().unwrap();
            }
            crate::lock(&registry).emit(turn("lane")).unwrap();
            crate::lock(&registry).refresh().unwrap();
            assert_eq!(
                told_of("lane", seen.events()),
                ["T19", "working", "\"turn\""],
                "lane first: {lane_first}"
            );
            if begun.is_pending() {
                write.await.unwrap();
            }
            term.kill(GRACE).unwrap();
        }
    }

    #[tokio::test]
    async fn bug_1026_a_note_that_starts_a_parents_turn_logs_working_before_it() {
        for lane_first in [true, false] {
            let path = dir(&format!("note-{lane_first}")).join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let lead = lane(&mut registry, "lead");
            let child = notifies(&mut registry, "child", "lead");
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            says(&child, "blocked");
            registry.refresh().unwrap();
            if !lane_first {
                registry.refresh().unwrap();
            }
            registry.emit(turn("lead")).unwrap();
            registry.refresh().unwrap();
            assert_eq!(
                told_of("lead", seen.events()),
                ["working", "T20", "\"turn\""],
                "lane first: {lane_first}"
            );
            lead.kill(GRACE).unwrap();
            child.kill(GRACE).unwrap();
        }
    }

    fn notifies(registry: &mut Registry, child: &str, parent: &str) -> Arc<Terminal> {
        let term = sleeper(registry, child);
        let parent = json!({"name": parent, "notify": true});
        let entry = registry.entries.get_mut(child).unwrap();
        entry.held.info.parent = Some(serde_json::from_value(parent).unwrap());
        term
    }

    fn unwaitable() -> Arc<Terminal> {
        let size = Size { rows: 4, cols: 20 };
        let none: [(&str, &str); 0] = [];
        let first = Terminal::spawn(&["sleep", "100"], Path::new("/"), none, size).unwrap();
        let (master, past) = (first.master().unwrap(), History::default());
        let second = Terminal::adopt(master, first.pid(), &past, Some("")).unwrap();
        first.kill(GRACE).ok();
        let both = || [&first, &second].map(Terminal::try_wait);
        let ended = || both().iter().all(|t| !matches!(t, Ok(None)));
        assert!(clock::poll(clock::PATIENCE, ended), "both waits end");
        let [_, late] = both();
        let failed = if late.is_err() { second } else { first };
        assert!(failed.try_wait().is_err(), "one wait finds no child");
        Arc::new(failed)
    }

    fn breaks(registry: &mut Registry, name: &str) {
        let entry = registry.entries.get_mut(name).unwrap();
        (entry.term, entry.seen_changes) = (Some(unwaitable()), None);
    }

    fn exits(registry: &mut Registry, name: &str, term: &Arc<Terminal>) {
        let status = term.kill(GRACE).unwrap();
        registry.ended(name, term, status);
    }

    #[tokio::test]
    async fn bug_1026_a_note_logs_working_first_when_another_terminal_cannot_be_read() {
        for other in ["a-broken", "z-broken"] {
            let path = dir(&format!("note-{other}")).join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let lead = lane(&mut registry, "lead");
            let child = notifies(&mut registry, "child", "lead");
            sleeper(&mut registry, other).kill(GRACE).unwrap();
            breaks(&mut registry, other);
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            exits(&mut registry, "child", &child);
            registry.emit(turn("lead")).unwrap();
            assert!(registry.refresh().is_err(), "{other} cannot be read");
            registry.refresh().unwrap();
            assert_eq!(
                told_of("lead", seen.events()),
                ["working", "T20", "\"turn\""],
                "{other}"
            );
            assert!(registry.entries["lead"].notes.is_empty());
            lead.kill(GRACE).unwrap();
        }
    }

    #[tokio::test]
    async fn bug_1026_a_note_is_kept_until_its_parents_working_can_be_logged() {
        let path = dir("note-kept").join("state.json");
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let lead = lane(&mut registry, "lead");
        let child = notifies(&mut registry, "child", "lead");
        let mut seen = registry.log.events.subscribe(EventsParams::default());
        seen.events();
        breaks(&mut registry, "lead");
        exits(&mut registry, "child", &child);
        assert!(registry.refresh().is_err(), "the lead cannot be read");
        for _ in 0..2 {
            assert_eq!(registry.entries["lead"].notes.len(), 1);
            assert_eq!(told_of("lead", seen.events()), Vec::<String>::new());
            assert!(registry.refresh().is_ok(), "a kept note fails no refresh");
        }
        registry.entries.get_mut("lead").unwrap().term = Some(Arc::clone(&lead));
        registry.refresh().unwrap();
        assert!(registry.entries["lead"].notes.is_empty());
        registry.emit(turn("lead")).unwrap();
        assert_eq!(
            told_of("lead", seen.events()),
            ["working", "T20", "\"turn\""]
        );
        lead.kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn bug_1026_a_send_goes_out_when_another_terminal_cannot_be_read() {
        let path = dir("send-broken").join("state.json");
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let term = lane(&mut registry, "lane");
        sleeper(&mut registry, "a-broken").kill(GRACE).unwrap();
        let mut seen = registry.log.events.subscribe(EventsParams::default());
        seen.events();
        let params = serde_json::from_value(json!({"name": "lane", "text": "go"})).unwrap();
        let sent = registry.send(params).unwrap();
        breaks(&mut registry, "a-broken");
        let registry = Arc::new(Mutex::new(registry));
        sent.write(&registry).await.unwrap();
        crate::lock(&registry).emit(turn("lane")).unwrap();
        assert_eq!(
            told_of("lane", seen.events()),
            ["T19", "working", "\"turn\""]
        );
        term.kill(GRACE).unwrap();
    }

    async fn asks(
        registry: &crate::Shared,
        method: Method,
        params: Value,
    ) -> Result<Value, RpcError> {
        let mut session = crate::call::Session {
            protocol: Some(PROTOCOL),
            ..crate::call::Session::default()
        };
        let request = Request::new(1, method, params);
        crate::dispatch::dispatch(registry, &mut session, &request).await
    }

    #[tokio::test]
    async fn bug_1026_a_lane_tells_working_before_its_turn_when_another_terminal_cannot_be_read() {
        for other in ["a-broken", "z-broken"] {
            let path = dir(&format!("told-{other}")).join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let term = lane(&mut registry, "lane");
            sleeper(&mut registry, other).kill(GRACE).unwrap();
            breaks(&mut registry, other);
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            let registry = Arc::new(Mutex::new(registry));
            let state = json!({"name": "lane", "state": "working"});
            let told = asks(&registry, Method::State, state).await;
            let turn = serde_json::to_value(turn("lane")).unwrap();
            asks(&registry, Method::Emit, turn).await.unwrap();
            assert_eq!(
                told_of("lane", seen.events()),
                ["working", "T20", "\"turn\""],
                "{other}"
            );
            assert_eq!(told.unwrap()["reported"]["state"], "working", "{other}");
            crate::lock(&registry).refresh().unwrap();
            assert_eq!(told_of("lane", seen.events()), Vec::<String>::new());
            term.kill(GRACE).unwrap();
        }
    }

    fn told_lead(registry: &mut Registry, state: &str) -> String {
        let prompts = std::mem::take(&mut registry.entries.get_mut("lead").unwrap().held.notes);
        let (term, entry) = (registry.live("lead").unwrap(), &registry.entries["lead"]);
        assert_eq!(entry.info.reported.as_ref().unwrap().state, state);
        says(term, state);
        prompts.join("\n")
    }

    #[tokio::test]
    async fn bug_1026_a_childs_news_outlives_a_refresh_that_fails_after_it() {
        for state in ["blocked", "waiting-approval", "rate-limited", "error"] {
            for other in ["a-broken", "z-broken"] {
                let path = dir(&format!("news-{state}-{other}")).join("state.json");
                let mut registry =
                    Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
                let lead = lane(&mut registry, "lead");
                says(&lead, "working");
                let child = notifies(&mut registry, "child", "lead");
                registry.refresh().unwrap();
                sleeper(&mut registry, other).kill(GRACE).unwrap();
                breaks(&mut registry, other);
                says(&child, state);
                assert!(registry.refresh().is_err(), "{other} cannot be read");
                says(&child, "working");
                for _ in 0..2 {
                    registry.refresh().unwrap();
                }
                let want = match other {
                    "a-broken" => String::new(),
                    _ => format!("[shed] child {state}"),
                };
                assert_eq!(told_lead(&mut registry, "working"), want, "{other}");
                says(&child, state);
                registry.refresh().unwrap();
                registry.refresh().unwrap();
                let told = told_lead(&mut registry, "working");
                assert_eq!(told, format!("[shed] child {state}"), "told once");
                lead.kill(GRACE).unwrap();
                child.kill(GRACE).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn bug_1026_a_blocked_childs_note_starts_its_parents_turn_after_a_failed_refresh() {
        let path = dir("news-turn").join("state.json");
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let lead = lane(&mut registry, "lead");
        let child = notifies(&mut registry, "child", "lead");
        sleeper(&mut registry, "z-broken").kill(GRACE).unwrap();
        breaks(&mut registry, "z-broken");
        let mut seen = registry.log.events.subscribe(EventsParams::default());
        seen.events();
        says(&child, "blocked");
        assert!(registry.refresh().is_err(), "z-broken cannot be read");
        registry.save_now().unwrap();
        let owed = json!([["lead", "[shed] child blocked"]]);
        let kept = |path: &Path| saved(path)["terminals"][0]["owed"].clone();
        assert_eq!(kept(&path), owed, "a restart keeps the note too");
        registry.refresh().unwrap();
        registry.save_now().unwrap();
        assert_eq!(kept(&path), Value::Null);
        registry.emit(turn("lead")).unwrap();
        registry.refresh().unwrap();
        assert_eq!(
            told_of("lead", seen.events()),
            ["working", "T20", "\"turn\""]
        );
        lead.kill(GRACE).unwrap();
        child.kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn bug_1026_an_exit_and_a_flow_step_outlive_a_refresh_that_fails_after_them() {
        let path = dir("news-exit").join("state.json");
        let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
        let lead = lane(&mut registry, "lead");
        says(&lead, "working");
        let child = notifies(&mut registry, "child", "lead");
        let other = sleeper(&mut registry, "other");
        registry.refresh().unwrap();
        sleeper(&mut registry, "z-broken").kill(GRACE).unwrap();
        breaks(&mut registry, "z-broken");
        says(&child, "error");
        says(&other, "done");
        child.kill(GRACE).unwrap();
        assert!(registry.refresh().is_err(), "z-broken cannot be read");
        registry.refresh().unwrap();
        assert!(!registry.entries["child"].live(), "its exit is recorded");
        assert_eq!(registry.get("other").unwrap().flow.row, "T16");
        let told = told_lead(&mut registry, "working");
        assert_eq!(told, "[shed] child error\n[shed] child exited 143");
        lead.kill(GRACE).unwrap();
        other.kill(GRACE).unwrap();
    }

    #[tokio::test]
    async fn bug_1026_a_send_to_a_lane_that_cannot_be_read_moves_nothing() {
        for held in [false, true] {
            let path = dir(&format!("send-unread-{held}")).join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            lane(&mut registry, "lane").kill(GRACE).unwrap();
            breaks(&mut registry, "lane");
            assert!(registry.refresh().is_err(), "the lane cannot be read");
            let before = registry.get("lane").unwrap();
            assert_eq!(before.flow.row, "T16");
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            let draft = Arc::clone(&registry.entries["lane"].draft);
            let turn = draft.admit(0).filter(|_| held);
            let registry = Arc::new(Mutex::new(registry));
            let message = json!({"name": "lane", "text": "go"});
            let mut sent = std::pin::pin!(asks(&registry, Method::Send, message));
            let first = std::future::poll_fn(|cx| Poll::Ready(sent.as_mut().poll(cx))).await;
            assert_eq!(first.is_pending(), held, "only a held send waits");
            drop(turn);
            let refused = match first {
                Poll::Ready(refused) => refused,
                Poll::Pending => sent.await,
            };
            assert_eq!(refused.unwrap_err().code, ErrorCode::Internal.code());
            let registry = crate::lock(&registry);
            assert_eq!(registry.get("lane").unwrap(), before, "held: {held}");
            assert_eq!(told_of("lane", seen.events()), Vec::<String>::new());
            let report = registry.entries["lane"].term.as_ref().unwrap().report();
            assert!(report.is_none(), "{report:?}");
        }
    }

    fn failures() -> [(Value, State); 2] {
        let auth = format!("{}Please sign in again", crate::lane::AUTH);
        let limit = json!({"name": "lead", "state": "rate-limited", "note": "in 2h"});
        let login = json!({"name": "lead", "state": "error", "note": auth});
        [(limit, State::AtLimit), (login, State::SignedOut)]
    }

    #[tokio::test]
    async fn bug_1026_a_failure_reported_over_a_queued_note_still_marks_the_account() {
        for (report, want) in failures() {
            let root = dir(&format!("queued-{want:?}"));
            let providers = root.join("providers");
            std::fs::create_dir_all(&providers).unwrap();
            let record = "id = \"capped\"\nagent = \"capped\"\nconfig_dir_var = \"CAPPED_HOME\"\n";
            std::fs::write(providers.join("capped.toml"), record).unwrap();
            let path = root.join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let lead = lane(&mut registry, "lead");
            registry.entries.get_mut("lead").unwrap().held.info.acp = Some("capped".to_owned());
            let child = notifies(&mut registry, "child", "lead");
            says(&lead, "working");
            says(&child, "blocked");
            registry.refresh().unwrap();
            assert_eq!(registry.entries["lead"].notes.len(), 1, "the note waits");
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            let registry = Arc::new(Mutex::new(registry));
            let state = report["state"].as_str().unwrap().to_owned();
            let told = asks(&registry, Method::State, report).await;
            assert_eq!(told.unwrap()["reported"]["state"], json!(state));
            crate::lock(&registry).emit(turn("lead")).unwrap();
            assert_eq!(
                told_of("lead", seen.events()),
                [&state, "working", "\"turn\""]
            );
            let provider = crate::accounts::records_in(&providers);
            let provider = provider.into_iter().find(|r| r.agent == "capped").unwrap();
            let store = shed_accounts::Store::beside(&path);
            let marked = move || {
                let account = store.account(&provider, "default").ok();
                account.and_then(|a| a.flow).map(|f| f.state) == Some(want)
            };
            let marked = tokio::task::spawn_blocking(move || clock::poll(clock::PATIENCE, marked));
            assert!(marked.await.unwrap(), "{state} marks the account");
            lead.kill(GRACE).unwrap();
            child.kill(GRACE).unwrap();
        }
    }

    #[tokio::test]
    async fn bug_1026_a_failure_reported_as_a_child_exits_is_answered_as_reported() {
        for (report, want) in failures() {
            let path = dir(&format!("exit-{want:?}")).join("state.json");
            let mut registry = Registry::load(&path, Path::new("shed.sock"), Vec::new()).unwrap();
            let lead = lane(&mut registry, "lead");
            let child = notifies(&mut registry, "child", "lead");
            says(&lead, "working");
            registry.refresh().unwrap();
            child.kill(GRACE).unwrap();
            let mut seen = registry.log.events.subscribe(EventsParams::default());
            seen.events();
            let state = report["state"].as_str().unwrap().to_owned();
            let registry = Arc::new(Mutex::new(registry));
            let told = asks(&registry, Method::State, report).await;
            assert_eq!(told.unwrap()["reported"]["state"], json!(state));
            crate::lock(&registry).emit(turn("lead")).unwrap();
            assert_eq!(
                told_of("lead", seen.events()),
                [&state, "working", "\"turn\""]
            );
            lead.kill(GRACE).unwrap();
        }
    }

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
