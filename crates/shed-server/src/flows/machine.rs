use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use shed_core::clock::unix_now;
use shed_proto::flow::machine::{Action, Fact, Machine, State};
use shed_proto::flow::{Flow, FlowReport, Link, Mode};
use shed_proto::{LinkInfo, MachineInfo};

use super::{Driven, fresh, shadow};
use crate::links::Links;
use crate::{Error, Shared, lock, machines};

const KEPT: u64 = 86_400;
const FILE: &str = "file";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    target: String,
    flow: Flow<State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<String>,
}

struct Entry {
    target: String,
    flow: Driven<Machine>,
    by: Option<String>,
    fed: Option<Fact>,
}

type Stamp = Option<(SystemTime, u64)>;

pub(crate) struct Machines {
    file: Mutex<Option<PathBuf>>,
    all: Mutex<BTreeMap<String, Entry>>,
    report: Arc<Mutex<FlowReport>>,
    stamp: Mutex<Stamp>,
    saved: Mutex<BTreeMap<String, Kept>>,
}

impl Default for Machines {
    fn default() -> Self {
        Self {
            file: Mutex::default(),
            all: Mutex::default(),
            report: super::driven::<Machine>(),
            stamp: Mutex::default(),
            saved: Mutex::default(),
        }
    }
}

impl Machines {
    pub(crate) fn flow(&self) -> FlowReport {
        let subjects = lock(&self.all).len();
        FlowReport {
            subjects: u64::try_from(subjects).unwrap_or(u64::MAX),
            ..lock(&self.report).clone()
        }
    }
}

fn kept_file(state: &Path) -> PathBuf {
    state.with_file_name("machines.json")
}

pub(crate) fn start(links: &Links, registry: &Shared, state: &Path) {
    let m = &links.machines;
    *lock(&m.report) = fresh::<Machine>(&shadow::counts(state), Mode::Drive);
    let file = kept_file(state);
    let kept: BTreeMap<String, Kept> = fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let resumed = kept.iter().map(|(name, k)| {
        let flow = Driven::resume(&m.report, &k.flow);
        let (target, by) = (k.target.clone(), k.by.clone());
        let entry = Entry {
            target,
            flow,
            by,
            fed: None,
        };
        (name.clone(), entry)
    });
    *lock(&m.all) = resumed.collect();
    *lock(&m.saved) = kept;
    *lock(&m.file) = Some(file);
    tick(links, registry, unix_now(), true);
}

fn entry(m: &Machines, target: &str, now: u64) -> Entry {
    Entry {
        target: target.to_owned(),
        flow: Driven::new(&m.report, now),
        by: None,
        fed: None,
    }
}

fn step(links: &Links, registry: &Shared, name: &str, e: &mut Entry, fact: Fact, now: u64) {
    if let Some(action) = e.flow.on(fact, now) {
        act(links, registry, name, e, action).ok();
    }
}

fn act(
    links: &Links,
    registry: &Shared,
    name: &str,
    e: &mut Entry,
    action: Action,
) -> Result<(), Error> {
    let machine = machines::Machine {
        name: name.to_owned(),
        target: e.target.clone(),
    };
    e.fed = None;
    match action {
        Action::Link => {
            machines::put(&links.config, &machine)?;
            links.link_to(registry, &machine);
        }
        Action::Relink => {
            machines::put(&links.config, &machine)?;
            links.unlink(name);
            links.link_to(registry, &machine);
        }
        Action::Unlink => {
            links.unlink(name);
            machines::take(&links.config, name)?;
        }
        Action::Hold => links.unlink(name),
    }
    Ok(())
}

fn listed(links: &Links, registry: &Shared, all: &mut BTreeMap<String, Entry>, now: u64) {
    let Ok(file) = machines::load(&links.config) else {
        return;
    };
    for m in &file {
        let e = all
            .entry(m.name.clone())
            .or_insert_with(|| entry(&links.machines, &m.target, now));
        e.target.clone_from(&m.target);
        if e.flow.kept().state == State::Removed {
            e.by = Some(FILE.to_owned());
            step(links, registry, &m.name, e, Fact::Listed, now);
        }
    }
    for (name, e) in all.iter_mut() {
        if e.flow.kept().state != State::Removed && !file.iter().any(|m| m.name == *name) {
            e.by = Some(FILE.to_owned());
            step(links, registry, name, e, Fact::Unlisted, now);
        }
    }
}

fn stamp(config: &Path) -> Stamp {
    let meta = fs::metadata(config).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn link_fact(link: Option<&shed_proto::Link>) -> Option<Fact> {
    let link = link?;
    match link.flow.as_ref()?.state {
        Link::Up | Link::Slow => Some(Fact::LinkUp),
        Link::Down if link.error.is_some() => Some(Fact::LinkDown),
        _ => None,
    }
}

pub(crate) fn tick(links: &Links, registry: &Shared, now: u64, minute: bool) {
    let m = &links.machines;
    let mut all = lock(&m.all);
    let stamp = stamp(&links.config);
    if minute || *lock(&m.stamp) != stamp {
        *lock(&m.stamp) = stamp;
        listed(links, registry, &mut all, now);
    }
    let held = links.report();
    for (name, e) in all.iter_mut() {
        if !matches!(e.flow.kept().state, State::Removed | State::KeyChanged) {
            let target = e.target.clone();
            let name = name.clone();
            links.link_to(registry, &machines::Machine { name, target });
        }
        if let Some(fact) = link_fact(held.get(name)).filter(|f| e.fed != Some(*f)) {
            step(links, registry, name, e, fact, now);
            e.fed = Some(fact);
        }
        if let Some(action) = e.flow.tick(now) {
            act(links, registry, name, e, action).ok();
        }
    }
    all.retain(|_, e| {
        let flow = e.flow.kept();
        flow.state != State::Removed || flow.since + KEPT > now
    });
    save(m, &all);
}

fn save(m: &Machines, all: &BTreeMap<String, Entry>) {
    let kept: BTreeMap<String, Kept> = all
        .iter()
        .map(|(name, e)| {
            let (target, flow, by) = (e.target.clone(), e.flow.kept(), e.by.clone());
            (name.clone(), Kept { target, flow, by })
        })
        .collect();
    let mut saved = lock(&m.saved);
    let Some(file) = lock(&m.file).clone().filter(|_| *saved != kept) else {
        return;
    };
    let written = serde_json::to_vec(&kept).map_err(std::io::Error::from);
    if written
        .and_then(|b| shadow::write_atomic(&file, &b))
        .is_ok()
    {
        *saved = kept;
    }
}

pub(crate) fn add(
    links: &Links,
    registry: &Shared,
    machine: &machines::Machine,
    by: &str,
) -> Result<(), Error> {
    let now = unix_now();
    let mut all = lock(&links.machines.all);
    listed(links, registry, &mut all, now);
    let e = all
        .entry(machine.name.clone())
        .or_insert_with(|| entry(&links.machines, &machine.target, now));
    let removed = e.flow.kept().state == State::Removed;
    let fact = if !removed && e.target != machine.target {
        Fact::Change
    } else {
        Fact::Add
    };
    e.target.clone_from(&machine.target);
    e.by = Some(by.to_owned());
    let done = match e.flow.on(fact, now) {
        Some(action) => act(links, registry, &machine.name, e, action),
        None => Ok(()),
    };
    save(&links.machines, &all);
    done
}

pub(crate) fn rm(links: &Links, registry: &Shared, name: &str, by: &str) -> Result<(), Error> {
    let now = unix_now();
    let mut all = lock(&links.machines.all);
    listed(links, registry, &mut all, now);
    let Some(e) = all.get_mut(name) else {
        return Ok(());
    };
    if e.flow.kept().state != State::Removed {
        e.by = Some(by.to_owned());
    }
    let done = match e.flow.on(Fact::Rm, now) {
        Some(action) => act(links, registry, name, e, action),
        None => Ok(()),
    };
    save(&links.machines, &all);
    done
}

pub(crate) fn ls(links: &Links) -> Vec<MachineInfo> {
    let all = lock(&links.machines.all);
    let held = links.report();
    let info = |l: &shed_proto::Link| {
        Some(LinkInfo {
            flow: l.flow.clone()?,
            last_up: l.down_since,
            error: l.error.clone(),
            hello: l.hello.clone(),
            os: l.os.clone(),
            arch: l.arch.clone(),
            home: l.home.clone(),
            proxy: l.proxy,
        })
    };
    let one = |(name, e): (&String, &Entry)| {
        let flow = e.flow.kept();
        let linked = !matches!(flow.state, State::Removed | State::KeyChanged);
        MachineInfo {
            name: name.clone(),
            target: e.target.clone(),
            link: held.get(name).filter(|_| linked).and_then(info),
            flow,
            by: e.by.clone(),
        }
    };
    all.iter().map(one).collect()
}

#[cfg(test)]
mod tests;
