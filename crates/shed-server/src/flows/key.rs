use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize as _;
use serde_json::Value;
use shed_accounts::keys::Keys;
use shed_accounts::signers::Signers;
use shed_proto::flow::key::{self as table, Action, Fact, State};
use shed_proto::flow::{FlowName, FlowReport, Life};
use shed_proto::{ErrorCode, Event, EventKind, Method, ProxyKey, RpcError, TerminalInfo};

use super::{Driven, Fold, placed};
use crate::call::invalid;
use crate::links::Links;
use crate::{Shared, lock};

#[derive(Default)]
struct Flying(Mutex<BTreeMap<String, bool>>);

pub(super) fn held() -> Arc<Fold<table::Key>> {
    shed_core::host::own()
}

fn flying() -> Arc<Flying> {
    shed_core::host::own()
}

fn is_live(k: &ProxyKey) -> bool {
    k.flow.as_ref().is_some_and(|f| f.state != State::Ended)
}

pub(crate) fn serving(state: &Path, terminal: &str) -> Option<(ProxyKey, Option<String>)> {
    let mut live = Keys::beside(state).ls();
    live.retain(|k| k.terminal == terminal && is_live(k));
    let newest = live.first()?.clone();
    let signers = Signers::beside(state);
    let signed = |k: ProxyKey| signers.of(&k.id).map(|id| (k, Some(id)));
    let mut run = live.into_iter().filter(|k| k.run == newest.run);
    run.find_map(signed).or(Some((newest, None)))
}

fn tracker(k: &ProxyKey) -> Arc<Driven<table::Key>> {
    held().subject(&k.id, || {
        k.flow
            .clone()
            .unwrap_or_else(|| placed(State::Ended, k.created))
    })
}

fn step(keys: &Keys, k: &ProxyKey, fact: Fact, terminal: Option<&str>) {
    let driven = tracker(k);
    held().on(&k.id, &driven, fact, shed_core::clock::unix_now());
    save(keys, &k.id, &driven, terminal);
}

fn save(keys: &Keys, id: &str, driven: &Driven<table::Key>, terminal: Option<&str>) {
    let flow = driven.kept();
    if flow.state == State::Ended {
        lock(&held().held).remove(id);
    }
    keys.flowed(id, &flow, terminal);
}

fn on(k: &ProxyKey, machine: &str) -> bool {
    let at = k.terminal.split_once('/');
    is_live(k) && at.is_some_and(|(m, _)| m == machine)
}

fn runs(k: &ProxyKey, name: &str, id: &str) -> bool {
    let at = k.terminal.split_once('/').map(|(_, n)| n);
    let named = at == Some(name);
    if k.run.is_empty() {
        named
    } else {
        k.run == id && (named || at == Some(""))
    }
}

fn flies(k: &ProxyKey, ended: bool) -> bool {
    let flying = flying();
    let mut flying = lock(&flying.0);
    let seen = flying.get_mut(&k.id).map(|seen| *seen |= ended);
    seen.is_some()
}

pub(crate) fn issue(
    state: &Path,
    (machine, name, run): (&str, &str, &str),
    who: (&str, &str),
    auto: bool,
) -> Result<(String, ProxyKey), RpcError> {
    let terminal = format!("{machine}/{name}");
    let (secret, key) = Keys::beside(state).mint((&terminal, run), who, auto)?;
    lock(&flying().0).insert(key.id.clone(), false);
    tracker(&key);
    Ok((secret, key))
}

pub(crate) fn answered(state: &Path, key: &ProxyKey, answer: &Result<Value, RpcError>) {
    let ended = lock(&flying().0).remove(&key.id).unwrap_or_default();
    let lost = [ErrorCode::NoLink, ErrorCode::Version, ErrorCode::NotSaved].map(ErrorCode::code);
    let (fact, terminal) = match answer {
        Ok(info) => (answer_of(info), info.get("name").and_then(Value::as_str)),
        Err(e) if lost.contains(&e.code) => (Fact::Unknown, None),
        Err(_) => (Fact::Refused, None),
    };
    step(&Keys::beside(state), key, fact, terminal);
    if ended && matches!(fact, Fact::Started) {
        lock(&held().owed).push((key.id.clone(), Action::Find));
    }
}

pub(crate) fn issue_local(
    state: &Path,
    (name, run): (&str, &str),
    who: (&str, &str),
    auto: bool,
) -> Result<(String, ProxyKey), RpcError> {
    let keys = Keys::beside(state);
    let (secret, key) = keys.mint((name, run), who, auto)?;
    step(&keys, &key, Fact::Started, Some(name));
    Ok((secret, key))
}

pub(crate) fn end_local(state: &Path, id_or_run: &str) {
    let keys = Keys::beside(state);
    for k in keys.ls() {
        if is_live(&k) && !k.terminal.contains('/') && (k.id == id_or_run || k.run == id_or_run) {
            step(&keys, &k, Fact::Gone, None);
        }
    }
}

pub(crate) fn end_lost(state: &Path, running: impl Fn(&str) -> bool) {
    let keys = Keys::beside(state);
    for k in keys.ls() {
        if is_live(&k) && !k.terminal.contains('/') && !running(&k.run) {
            step(&keys, &k, Fact::Gone, None);
        }
    }
}

pub(crate) fn revoke(state: &Path, id: &str) -> Result<(), RpcError> {
    let keys = Keys::beside(state);
    let Some(key) = keys.ls().into_iter().find(|k| k.id == id) else {
        return Err(invalid(format!("no key {id}")));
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

fn answer_of(info: &Value) -> Fact {
    let ran = TerminalInfo::deserialize(info);
    match ran.as_ref().map(of) {
        Ok(Fact::Gone) => Fact::Gone,
        _ => Fact::Started,
    }
}

pub(crate) fn listed(state: &Path, machine: &str, there: &[TerminalInfo]) {
    let keys = Keys::beside(state);
    let ours = |k: &ProxyKey| on(k, machine) && !flies(k, false);
    for k in keys.ls().into_iter().filter(ours) {
        if let Some(t) = there.iter().find(|t| runs(&k, &t.name, &t.id)) {
            step(&keys, &k, of(t), Some(&format!("{machine}/{}", t.name)));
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
    let Some((machine, name)) = e.name.split_once('/') else {
        return;
    };
    let fact = if matches!(to.as_str(), "gone" | "free") {
        Fact::Gone
    } else {
        Fact::Alive
    };
    let keys = Keys::beside(state);
    let ours = |k: &ProxyKey| !k.run.is_empty() && runs(k, name, id) && on(k, machine);
    for k in keys.ls().into_iter().filter(ours) {
        if !flies(&k, matches!(fact, Fact::Gone)) {
            step(&keys, &k, fact, Some(&e.name));
        }
    }
}

pub(crate) fn tick(state: &Path, now: u64) {
    held().tick(now, |id, driven| {
        save(&Keys::beside(state), id, driven, None);
    });
}

pub(crate) async fn act(registry: &Shared, links: &Links) {
    let owed: BTreeSet<String> = held().owed().into_iter().map(|(id, _)| id).collect();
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
    held().resume(kept);
    for k in Keys::beside(state).ls() {
        if is_live(&k) {
            tracker(&k);
        }
    }
}

#[cfg(test)]
mod tests;
