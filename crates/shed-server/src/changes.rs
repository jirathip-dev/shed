use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::broadcast::{self, Receiver, Sender, error::RecvError};

use crate::events::Line;
use crate::machines::Machine;
use crate::proto::{AccountState, Change, LinkState};
use crate::{HEARTBEAT, lock, send};

const BACKLOG: usize = 1_024;
const BEAT: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"heartbeat\"}\n";
const LAGGED: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"lagged\"}\n";

pub(crate) type Accounts = BTreeMap<(String, String), AccountState>;

pub(crate) struct Changes {
    sent: Sender<Line>,
    accounts: Mutex<Option<Accounts>>,
    links: Mutex<BTreeSet<String>>,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            sent: broadcast::channel(BACKLOG).0,
            accounts: Mutex::default(),
            links: Mutex::default(),
        }
    }
}

impl Changes {
    pub(crate) fn send(&self, change: &Change) {
        let mut line = serde_json::to_vec(change).unwrap_or_default();
        line.push(b'\n');
        self.sent.send(line.into()).ok();
    }

    pub(crate) fn subscribe(&self) -> Receiver<Line> {
        self.sent.subscribe()
    }

    pub(crate) fn links(&self, machines: &[Machine]) {
        let mut held = lock(&self.links);
        let now: BTreeSet<String> = machines.iter().map(|m| m.name.clone()).collect();
        for machine in held.difference(&now) {
            let machine = machine.clone();
            self.send(&Change::LinkRemoved { machine });
        }
        for machine in now.difference(&held) {
            let (machine, state) = (machine.clone(), LinkState::Down);
            self.send(&Change::LinkAdded { machine, state });
        }
        *held = now;
    }

    pub(crate) fn link(&self, machine: &str, state: LinkState) {
        if lock(&self.links).contains(machine) {
            let machine = machine.to_owned();
            self.send(&Change::LinkState { machine, state });
        }
    }

    pub(crate) fn accounts(&self, now: Accounts) {
        let mut held = lock(&self.accounts);
        for change in held.as_ref().map(|was| diff(was, &now)).unwrap_or_default() {
            self.send(&change);
        }
        *held = Some(now);
    }
}

fn diff(was: &Accounts, now: &Accounts) -> Vec<Change> {
    let changed = now.iter().filter_map(|((provider, name), &state)| {
        let (provider, name) = (provider.clone(), name.clone());
        match was.get(&(provider.clone(), name.clone())) {
            None => Some(Change::AccountAdded {
                provider,
                name,
                state,
            }),
            Some(old) if *old != state => Some(Change::AccountState {
                provider,
                name,
                state,
            }),
            Some(_) => None,
        }
    });
    let gone = was.keys().filter(|k| !now.contains_key(*k));
    let gone = gone.map(|(provider, name)| Change::AccountRemoved {
        provider: provider.clone(),
        name: name.clone(),
    });
    changed.chain(gone).collect()
}

pub(crate) async fn stream(mut changes: Receiver<Line>, out: &mut OwnedWriteHalf, beats: bool) {
    loop {
        let next = if beats {
            tokio::time::timeout(HEARTBEAT, changes.recv()).await
        } else {
            Ok(changes.recv().await)
        };
        let written = match next {
            Ok(Ok(line)) => send(out, &line).await,
            Ok(Err(RecvError::Lagged(_))) => {
                send(out, LAGGED).await;
                return;
            }
            Ok(Err(RecvError::Closed)) => return,
            Err(_) => send(out, BEAT).await,
        };
        if !written {
            return;
        }
    }
}
