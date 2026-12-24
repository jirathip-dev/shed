use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use shed_accounts::keys::Keys;
use shed_proto::flow::key::{self as table, Action, Fact, State};
use shed_proto::flow::{Flow, FlowName, FlowReport, Life};
use shed_proto::{ErrorCode, Event, EventKind, Method, ProxyKey, RpcError, TerminalInfo};

use super::{Driven, driven};
use crate::links::Links;
use crate::{Shared, lock};

struct Held {
    report: Arc<Mutex<FlowReport>>,
    keys: Mutex<BTreeMap<String, Arc<Driven<table::Key>>>>,
    flying: Mutex<BTreeSet<String>>,
    owed: Mutex<Vec<String>>,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            report: driven::<table::Key>(),
            keys: Mutex::default(),
            flying: Mutex::default(),
            owed: Mutex::default(),
        }
    }
}

fn held() -> Arc<Held> {
    shed_core::host::own()
}

fn is_live(k: &ProxyKey) -> bool {
    k.flow.as_ref().is_some_and(|f| f.state != State::Ended)
}

fn tracker(k: &ProxyKey) -> Arc<Driven<table::Key>> {
    let resume = || {
        let flow = k.flow.clone().unwrap_or_else(|| Flow {
            state: State::Ended,
            since: k.created,
            row: String::new(),
            stuck: None,
        });
        Arc::new(Driven::resume(&held().report, &flow))
    };
    Arc::clone(
        lock(&held().keys)
            .entry(k.id.clone())
            .or_insert_with(resume),
    )
}

fn step(keys: &Keys, k: &ProxyKey, fact: Fact, terminal: Option<&str>) {
    let driven = tracker(k);
    if let Some(Action::Find) = driven.on(fact, shed_core::clock::unix_now()) {
        lock(&held().owed).push(k.id.clone());
    }
    save(keys, &k.id, &driven, terminal);
}

fn save(keys: &Keys, id: &str, driven: &Driven<table::Key>, terminal: Option<&str>) {
    let flow = driven.kept();
    if flow.state == State::Ended {
        lock(&held().keys).remove(id);
    }
    keys.flowed(id, &flow, terminal);
}

fn on(k: &ProxyKey, machine: &str) -> bool {
    is_live(k)
        && k.terminal
            .split_once('/')
            .is_some_and(|(m, _)| m == machine)
        && !lock(&held().flying).contains(&k.id)
}

pub(crate) fn issue(
    state: &Path,
    (machine, name, run): (&str, &str, &str),
    who: (&str, &str),
    auto: bool,
) -> Result<(String, ProxyKey), RpcError> {
    let terminal = format!("{machine}/{name}");
    let (secret, key) = Keys::beside(state).mint((&terminal, run), who, auto)?;
    lock(&held().flying).insert(key.id.clone());
    tracker(&key);
    Ok((secret, key))
}

pub(crate) fn answered(state: &Path, key: &ProxyKey, answer: &Result<Value, RpcError>) {
    lock(&held().flying).remove(&key.id);
    let lost = [ErrorCode::NoLink, ErrorCode::Version].map(ErrorCode::code);
    let (fact, terminal) = match answer {
        Ok(info) => (Fact::Started, info.get("name").and_then(Value::as_str)),
        Err(e) if lost.contains(&e.code) => (Fact::Unknown, None),
        Err(_) => (Fact::Refused, None),
    };
    step(&Keys::beside(state), key, fact, terminal);
}

pub(crate) fn revoke(state: &Path, id: &str) -> Result<(), RpcError> {
    let keys = Keys::beside(state);
    let Some(key) = keys.ls().into_iter().find(|k| k.id == id) else {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            format!("no key {id}"),
        ));
    };
    step(&keys, &key, Fact::Revoke, None);
    Ok(())
}

fn of(t: &TerminalInfo) -> Fact {
    match t.flow.state {
        Life::Gone => Fact::Gone,
        Life::Free if !t.live() => Fact::Gone,
        _ => Fact::Alive,
    }
}

pub(crate) fn listed(state: &Path, machine: &str, there: &[TerminalInfo]) {
    let keys = Keys::beside(state);
    for k in keys.ls().into_iter().filter(|k| on(k, machine)) {
        let name = k.terminal.split_once('/').map(|(_, n)| n);
        let ran = |t: &&TerminalInfo| {
            if k.run.is_empty() {
                Some(t.name.as_str()) == name
            } else {
                t.id == k.run
            }
        };
        if let Some(t) = there.iter().find(ran) {
            step(&keys, &k, of(t), None);
        }
    }
}

pub(crate) fn moved(state: &Path, e: &Event) {
    let EventKind::Flow {
        flow: FlowName::Terminal,
        id,
        to,
        ..
    } = &e.kind
    else {
        return;
    };
    let Some((machine, _)) = e.name.split_once('/') else {
        return;
    };
    let keys = Keys::beside(state);
    let ours = |k: &ProxyKey| !id.is_empty() && k.run == *id && on(k, machine);
    let Some(key) = keys.ls().into_iter().find(ours) else {
        return;
    };
    let fact = if matches!(to.as_str(), "gone" | "free") {
        Fact::Gone
    } else {
        Fact::Alive
    };
    step(&keys, &key, fact, None);
}

pub(crate) fn tick(state: &Path, now: u64) {
    let all: Vec<_> = (lock(&held().keys).iter())
        .map(|(id, d)| (id.clone(), Arc::clone(d)))
        .collect();
    for (id, driven) in all {
        let Some(step) = driven.ticked(now) else {
            continue;
        };
        if step.stuck.is_some() {
            save(&Keys::beside(state), &id, &driven, None);
        }
        if let Some(Action::Find) = step.run {
            lock(&held().owed).push(id);
        }
    }
}

pub(crate) async fn act(registry: &Shared, links: &Links) {
    let owed = std::mem::take(&mut *lock(&held().owed));
    if owed.is_empty() {
        return;
    }
    let state = lock(registry).path.clone();
    let keys = Keys::beside(&state).ls();
    let machines: BTreeSet<&str> = (keys.iter())
        .filter(|k| owed.contains(&k.id))
        .filter_map(|k| Some(k.terminal.split_once('/')?.0))
        .collect();
    let up = links.up();
    for machine in machines.into_iter().filter(|m| up.iter().any(|u| u == m)) {
        let ls = links.call(machine, Method::Ls, serde_json::json!({}));
        let ls = shed_core::clock::timeout(Duration::from_secs(10), ls).await;
        let ls = ls.ok().and_then(Result::ok);
        let mut there = ls
            .and_then(|v| serde_json::from_value::<Vec<TerminalInfo>>(v).ok())
            .unwrap_or_default();
        for t in &mut there {
            if let Some((_, name)) = t.name.split_once('/') {
                t.name = name.to_owned();
            }
        }
        listed(&state, machine, &there);
    }
}

pub(crate) fn resume(kept: &FlowReport, state: &Path) {
    *lock(&held().report) = kept.clone();
    for k in Keys::beside(state).ls() {
        if is_live(&k) {
            tracker(&k);
        }
    }
}

pub(crate) fn report() -> FlowReport {
    let subjects = u64::try_from(lock(&held().keys).len()).unwrap_or(u64::MAX);
    FlowReport {
        subjects,
        ..lock(&held().report).clone()
    }
}

#[cfg(test)]
mod tests;
