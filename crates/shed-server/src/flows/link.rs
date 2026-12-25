use std::collections::BTreeMap;
use std::io::{BufRead as _, Write as _};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::Value;
use shed_client::Conn;
use shed_core::clock::unix_now;
use shed_proto::flow::link::{Action, Fact};
use shed_proto::{Event, EventKind, EventsParams, Method, TerminalInfo};

use crate::links::Held;
use crate::machines::{self, Said};
use crate::{Error, lock};

const LATE: u64 = 20;
const SILENT: u64 = 30;

pub(crate) struct Pace {
    last: u64,
    beats: u8,
}

impl Pace {
    pub(crate) fn new(now: u64) -> Self {
        Self {
            last: now,
            beats: 0,
        }
    }

    pub(crate) fn line(&mut self, now: u64) -> Fact {
        let gap = now.saturating_sub(self.last);
        self.last = now;
        if gap > LATE {
            self.beats = 0;
            return Fact::Late;
        }
        self.beats = self.beats.saturating_add(1);
        if self.beats < 4 {
            return Fact::Beat;
        }
        self.beats = 0;
        Fact::Steady
    }

    pub(crate) fn silent(&self, now: u64) -> bool {
        now.saturating_sub(self.last) >= SILENT
    }
}

pub(crate) fn act(held: &Arc<Held>, action: Action) {
    let held = Arc::clone(held);
    shed_core::host::spawn(move || match action {
        Action::Dial => dial(&held),
        Action::Learn => learn(&held),
        Action::Fresh => fresh(&held),
        Action::Cut => held.cut(),
    });
}

pub(crate) fn line(held: &Arc<Held>, now: u64) {
    let fact = lock(&held.pace).line(now);
    held.fact(fact, now);
}

pub(crate) fn quiet(held: &Arc<Held>, now: u64) {
    if held.up() && lock(&held.pace).silent(now) {
        held.fact(Fact::Silent, now);
    }
}

pub(crate) fn late(held: &Arc<Held>, bound: Duration, alone: bool) {
    if !alone {
        let why = format!("a call got no answer in {} s", bound.as_secs());
        lock(&held.link).error = Some(why);
        lock(&held.pace).beats = 0;
        held.fact(Fact::CallLate, unix_now());
    }
}

fn dial(held: &Arc<Held>) {
    let Ok(_dialing) = held.dialing.try_lock() else {
        return;
    };
    let (machine, control) = (&held.machine, &held.control);
    let host = shed_core::host::given();
    let (calls_res, events_res) = std::thread::scope(|s| {
        let first = s.spawn(|| shed_core::host::within(host, || machines::line(machine, control)));
        let second = machines::line(machine, control);
        let first = first
            .join()
            .unwrap_or_else(|_| Err(Error::Config("dial thread failed".to_owned())));
        (first, second)
    });
    let pair = calls_res.and_then(|calls| Ok((calls, events_res?)));
    let ((calls, calls_line, _), (mut events, events_line, said)) = match pair {
        Ok(pair) => pair,
        Err(e) => {
            let refused = matches!(e, Error::MachineVersion { .. });
            lock(&held.link).error = Some(e.to_string());
            let fact = if refused {
                Fact::Refused
            } else {
                Fact::DialFailed
            };
            return held.fact(fact, unix_now());
        }
    };
    let params = EventsParams {
        labels: BTreeMap::new(),
        since: *lock(&held.since),
    };
    let beating = events.call::<_, Value>(Method::Heartbeat, &serde_json::json!({}));
    if beating
        .and_then(|_| events.call::<_, Value>(Method::Events, &params))
        .is_err()
    {
        return held.fact(Fact::DialFailed, unix_now());
    }
    let dial = held.dials.fetch_add(1, Ordering::Relaxed) + 1;
    *lock(&held.lines) = vec![calls_line, events_line];
    *lock(&held.calls) = Some(calls);
    lock(&held.link).error = None;
    let reader = Arc::clone(held);
    shed_core::host::spawn(move || read(&reader, events, &said, dial));
    held.fact(Fact::Dialed, unix_now());
}

fn learn(held: &Arc<Held>) {
    let dial = held.dials.load(Ordering::Relaxed);
    let mut calls = lock(&held.calls);
    let Some(conn) = calls.as_mut() else {
        return;
    };
    let [os, arch, home] = machines::facts(conn);
    let mut link = lock(&held.link);
    (link.hello, link.os, link.arch) = (Some(conn.server().clone()), os, arch);
    link.home = home.map(PathBuf::from);
    drop(link);
    let state = lock(&held.registry).path.clone();
    if let Ok(there) = conn.call::<_, Vec<TerminalInfo>>(Method::Ls, &serde_json::json!({})) {
        crate::flows::key::listed(&state, &held.machine.name, &there);
    }
    let relay = conn.call(Method::ProxyRelay, &serde_json::json!({})).ok();
    drop(calls);
    let (to, local) = (Arc::clone(held), crate::proxy::socket(&held.control));
    shed_core::host::spawn(move || crate::proxy::forward(&to, &to.machine, &local, relay, dial));
}

fn fresh(held: &Arc<Held>) {
    let dial = held.dials.load(Ordering::Relaxed);
    if let Some(line) = lock(&held.lines).first() {
        line.shutdown(Shutdown::Both).ok();
    }
    let Ok((calls, line, _)) = machines::line(&held.machine, &held.control) else {
        return held.cut();
    };
    let mut lines = lock(&held.lines);
    if held.dials.load(Ordering::Relaxed) == dial
        && let Some(old) = lines.first_mut()
    {
        *old = line;
        *lock(&held.calls) = Some(calls);
    }
}

fn read(held: &Arc<Held>, events: Conn, said: &Said, dial: u64) {
    let (mut reader, writer) = events.split();
    shed_core::host::spawn(move || beat(&writer));
    let mut text = String::new();
    let current = || held.dials.load(Ordering::Relaxed) == dial;
    loop {
        text.clear();
        match reader.read_line(&mut text) {
            Ok(0) | Err(_) => break,
            Ok(_) if !current() => break,
            Ok(_) => {}
        }
        line(held, unix_now());
        event(held, &text);
    }
    if !current() {
        return;
    }
    held.cut();
    *lock(&held.calls) = None;
    let why = lock(&held.link).error.take().or_else(|| said.last());
    lock(&held.link).error = Some(why.unwrap_or_else(|| "the event stream ended".to_owned()));
    held.fact(Fact::Closed, unix_now());
}

fn event(held: &Held, line: &str) {
    let Ok(e) = serde_json::from_str::<Event>(line) else {
        return;
    };
    *lock(&held.since) = Some(e.seq);
    let machine = &held.machine.name;
    let name = format!("{machine}/{}", e.name);
    let parent = e.parent.map(|p| format!("{machine}/{p}"));
    let e = Event { name, parent, ..e };
    if matches!(e.kind, EventKind::Flow { .. } | EventKind::State(_)) {
        held.watched.send(e.clone()).ok();
    }
    lock(&held.registry).log.events.push(e, true);
}

fn beat(mut writer: &UnixStream) {
    let line = shed_client::notification(Method::Heartbeat, &serde_json::json!({}));
    let line = line.unwrap_or_default();
    while writer.write_all(&line).is_ok() {
        shed_core::clock::sleep(crate::HEARTBEAT);
    }
}
