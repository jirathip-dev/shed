use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::broadcast::{self, Receiver, Sender, error::RecvError};

use shed_proto::flow::{Link, account::State};

use crate::events::Line;
use crate::machines::Machine;
use crate::proto::Change;
use crate::{HEARTBEAT, lock, send};

const BACKLOG: usize = 1_024;
const BEAT: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"heartbeat\"}\n";
const LAGGED: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"lagged\"}\n";

pub(crate) type Accounts = BTreeMap<(String, String), State>;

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
            let (machine, state) = (machine.clone(), Link::Down);
            self.send(&Change::LinkAdded { machine, state });
        }
        *held = now;
    }

    pub(crate) fn link(&self, machine: &str, state: Link) {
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

fn frame(next: Option<&Result<Line, RecvError>>) -> (Option<&[u8]>, bool) {
    match next {
        None => (Some(BEAT), true),
        Some(Ok(line)) => (Some(line), true),
        Some(Err(RecvError::Lagged(_))) => (Some(LAGGED), false),
        Some(Err(RecvError::Closed)) => (None, false),
    }
}

pub(crate) async fn stream(mut changes: Receiver<Line>, out: &mut OwnedWriteHalf, beats: bool) {
    loop {
        let next = if beats {
            tokio::time::timeout(HEARTBEAT, changes.recv()).await.ok()
        } else {
            Some(changes.recv().await)
        };
        let (line, more) = frame(next.as_ref());
        let Some(line) = line else { return };
        if !send(out, line).await || !more {
            return;
        }
    }
}

#[cfg(kani)]
mod laws {
    use super::*;
    use std::ptr;

    fn any_next(line: &Line) -> Option<Result<Line, RecvError>> {
        match kani::any::<u8>() % 4 {
            0 => None,
            1 => Some(Ok(line.clone())),
            2 => Some(Err(RecvError::Lagged(kani::any()))),
            _ => Some(Err(RecvError::Closed)),
        }
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn a_quiet_window_always_beats() {
        let line = Line::from(&b"{}\n"[..]);
        let events = [any_next(&line), any_next(&line), any_next(&line)];
        let (mut beats, mut sent, mut open) = (0, 0, true);
        for next in &events {
            if !open {
                break;
            }
            let (frame, more) = frame(next.as_ref());
            match next {
                None => {
                    assert!(frame.is_some_and(|f| ptr::eq(f, BEAT)) && more);
                    beats += 1;
                }
                Some(Ok(l)) => assert!(frame.is_some_and(|f| ptr::eq(f, &**l)) && more),
                Some(Err(RecvError::Lagged(_))) => {
                    assert!(frame.is_some_and(|f| ptr::eq(f, LAGGED)) && !more);
                }
                Some(Err(RecvError::Closed)) => assert!(frame.is_none() && !more),
            }
            sent += usize::from(frame.is_some());
            open = more;
        }
        let stop = events.iter().position(|e| matches!(e, Some(Err(_))));
        let read = stop.map_or(events.len(), |at| at + 1);
        let quiet = events.iter().take(read).filter(|e| e.is_none()).count();
        assert_eq!(beats, quiet);
        assert_eq!(open, stop.is_none());
        assert!(sent <= read);
    }
}
