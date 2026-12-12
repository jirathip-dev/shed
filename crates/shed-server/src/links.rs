use std::collections::BTreeMap;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use shed_core::clock::unix_now;
use shed_proto::flow::{FlowReport, link};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::call::blocking;
use crate::flows::{Driven, driven, link::Pace};
use crate::machines::{self, Machine};
use crate::proto::{ErrorCode, Event, Link, LinkState, Method, RpcError};
use crate::{Error, Shared, lock};
use shed_client::Conn;

mod names;

use names::named;
pub(crate) use names::remote;

pub(crate) struct Links {
    pub(crate) config: PathBuf,
    control: PathBuf,
    held: Mutex<BTreeMap<String, Arc<Held>>>,
    watched: UnboundedSender<Event>,
    flow: Arc<Mutex<FlowReport>>,
    pub(crate) changes: Arc<crate::changes::Changes>,
    pub(crate) machines: crate::flows::machine::Machines,
}

pub(crate) struct Held {
    pub(crate) machine: Machine,
    pub(crate) control: PathBuf,
    pub(crate) registry: Shared,
    pub(crate) watched: UnboundedSender<Event>,
    pub(crate) calls: Mutex<Option<Conn>>,
    pub(crate) link: Mutex<Link>,
    pub(crate) lines: Mutex<Vec<UnixStream>>,
    flow: Driven<link::Link>,
    pub(crate) dialing: Mutex<()>,
    pub(crate) dials: AtomicU64,
    pub(crate) since: Mutex<Option<u64>>,
    pub(crate) pace: Mutex<Pace>,
    gone: AtomicBool,
    changes: Arc<crate::changes::Changes>,
}

impl Held {
    fn new(links: &Links, machine: Machine, registry: &Shared, now: u64) -> Self {
        Self {
            machine,
            control: links.control.clone(),
            registry: Arc::clone(registry),
            watched: links.watched.clone(),
            calls: Mutex::new(None),
            link: Mutex::new(Link {
                down_since: Some(now),
                ..Link::default()
            }),
            lines: Mutex::default(),
            flow: Driven::new(&links.flow, now),
            dialing: Mutex::default(),
            dials: AtomicU64::default(),
            since: Mutex::default(),
            pace: Mutex::new(Pace::new(now)),
            gone: AtomicBool::default(),
            changes: Arc::clone(&links.changes),
        }
    }

    pub(crate) fn fact(self: &Arc<Self>, fact: link::Fact, now: u64) {
        if self.gone.load(Ordering::Relaxed) {
            return;
        }
        if fact == link::Fact::Dialed {
            *lock(&self.pace) = Pace::new(now);
        }
        self.moved(self.flow.on(fact, now), now);
    }

    fn moved(self: &Arc<Self>, action: Option<link::Action>, now: u64) {
        let up = self.up();
        let state = self.state();
        let mut link = lock(&self.link);
        link.down_since = (!up).then(|| link.down_since.unwrap_or(now));
        if link.state != state {
            link.state = state;
            self.changes.link(&self.machine.name, state);
        }
        drop(link);
        if let Some(action) = action {
            crate::flows::link::act(self, action);
        }
    }

    pub(crate) fn up(&self) -> bool {
        matches!(self.flow.kept().state, link::State::Up | link::State::Slow)
    }

    fn state(&self) -> LinkState {
        match self.flow.kept().state {
            link::State::Up | link::State::Slow => LinkState::Up,
            link::State::Hung | link::State::Reconnecting => LinkState::Reconnecting,
            link::State::Down => LinkState::Down,
        }
    }

    fn report(&self) -> Link {
        let flow = self.flow.kept();
        let state = self.state();
        let since = flow.since;
        Link {
            state,
            since,
            flow: Some(flow),
            ..lock(&self.link).clone()
        }
    }

    fn end(&self) {
        self.gone.store(true, Ordering::Relaxed);
        self.cut();
    }

    pub(crate) fn cut(&self) {
        for line in lock(&self.lines).iter() {
            line.shutdown(Shutdown::Both).ok();
        }
    }
}

impl Default for Links {
    fn default() -> Self {
        Self::new(PathBuf::new(), PathBuf::new()).0
    }
}

impl Links {
    pub(crate) fn new(config: PathBuf, control: PathBuf) -> (Self, UnboundedReceiver<Event>) {
        let (watched, rx) = unbounded_channel();
        let links = Self {
            config,
            control,
            held: Mutex::default(),
            watched,
            flow: driven::<link::Link>(),
            changes: Arc::default(),
            machines: crate::flows::machine::Machines::default(),
        };
        (links, rx)
    }

    pub(crate) fn link_to(&self, registry: &Shared, machine: &Machine) {
        let mut held = lock(&self.held);
        if held
            .get(&machine.name)
            .is_some_and(|h| h.machine == *machine)
        {
            return;
        }
        let link = Arc::new(Held::new(self, machine.clone(), registry, unix_now()));
        if let Some(old) = held.insert(machine.name.clone(), Arc::clone(&link)) {
            old.end();
        }
        self.changes
            .links(&held.values().map(|h| h.machine.clone()).collect::<Vec<_>>());
        crate::flows::link::act(&link, link::Action::Dial);
    }

    pub(crate) fn unlink(&self, name: &str) {
        let mut held = lock(&self.held);
        if let Some(old) = held.remove(name) {
            old.end();
            self.changes
                .links(&held.values().map(|h| h.machine.clone()).collect::<Vec<_>>());
        }
    }

    pub(crate) fn resume(&self, kept: &FlowReport) {
        *lock(&self.flow) = kept.clone();
    }

    pub(crate) fn flow(&self) -> FlowReport {
        let subjects = lock(&self.held).len();
        let flow = lock(&self.flow).clone();
        FlowReport {
            subjects: u64::try_from(subjects).unwrap_or(u64::MAX),
            ..flow
        }
    }

    pub(crate) fn tick(&self, now: u64) {
        let held: Vec<_> = lock(&self.held).values().cloned().collect();
        for h in held {
            crate::flows::link::quiet(&h, now);
            h.moved(h.flow.tick(now), now);
        }
    }

    pub(crate) fn report(&self) -> BTreeMap<String, Link> {
        let held = lock(&self.held);
        held.iter().map(|(m, h)| (m.clone(), h.report())).collect()
    }

    pub(crate) fn close_all(&self) {
        let mut held = lock(&self.held);
        for (_, h) in std::mem::take(&mut *held) {
            h.end();
        }
    }

    pub(crate) fn up(&self) -> Vec<String> {
        let held = lock(&self.held);
        let up = held.iter().filter(|(_, h)| h.up());
        up.map(|(m, _)| m.clone()).collect()
    }

    pub(crate) async fn call(
        &self,
        machine: &str,
        method: Method,
        params: Value,
    ) -> Result<Value, RpcError> {
        let held = lock(&self.held).get(machine).cloned();
        let name = machine.to_owned();
        let no_link = move |why: &str| RpcError::new(ErrorCode::NoLink, format!("{name}: {why}"));
        let Some(held) = held else {
            return Err(no_link("no such machine; see `shed machine ls`"));
        };
        if !held.up() {
            let Link {
                flow, since, error, ..
            } = held.report();
            return Err(match error {
                Some(message) if message.starts_with(ErrorCode::Version.name()) => RpcError {
                    code: ErrorCode::Version.code(),
                    message,
                    data: None,
                },
                error => {
                    let state = flow
                        .map(|f| crate::flows::wire(f.state))
                        .unwrap_or_default();
                    let why = error.map(|e| format!(": {e}")).unwrap_or_default();
                    no_link(&format!("link {state} since {since}{why}"))
                }
            });
        }
        let alone = matches!(method, Method::Wait | Method::Script);
        let pair = alone.then(|| machines::alone(&held.machine, &self.control));
        let (own, _ends) = pair.map_or((None, None), |(o, e)| (Some(o), Some(e)));
        let (bound, late, no) = (
            machines::bound(method, &params),
            Arc::clone(&held),
            no_link.clone(),
        );
        let answer = blocking(move || {
            if let Some(own) = own {
                return match own(method, &params) {
                    Err(Error::Client(shed_client::Error::Rpc(e))) => Err(e),
                    Err(e) => Err(no(&e.to_string())),
                    Ok(value) => Ok(value),
                };
            }
            let mut calls = lock(&held.calls);
            let Some(client) = calls.as_mut() else {
                return Err(no("no calls connection yet; a fresh one is being dialed"));
            };
            match client.call(method, &params) {
                Err(shed_client::Error::Rpc(e)) => Err(e),
                Err(e) => {
                    *calls = None;
                    Err(no(&e.to_string()))
                }
                Ok(value) => Ok(value),
            }
        });
        let answer = match bound {
            None => answer.await,
            Some(bound) => tokio::time::timeout(bound, answer)
                .await
                .unwrap_or_else(|_| {
                    crate::flows::link::late(&late, bound, alone);
                    Ok(Err(no_link(&format!("no answer in {} s", bound.as_secs()))))
                }),
        };
        let mut value = answer??;
        named(method, &mut value, machine);
        Ok(value)
    }
}

#[cfg(test)]
pub(crate) mod tests;
