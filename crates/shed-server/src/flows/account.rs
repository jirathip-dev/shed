use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_proto::flow::FlowReport;
use shed_proto::flow::account::{self as table, Action, Fact, State};
use shed_proto::{Account, Event, EventKind};

use super::{Driven, driven};
use crate::links::Links;
use crate::registry::Registry;
use crate::{Shared, lock};

struct Accounts {
    report: Arc<Mutex<FlowReport>>,
    held: Mutex<BTreeMap<String, Arc<Driven<table::Account>>>>,
    owed: Mutex<Vec<(String, Action)>>,
}

impl Default for Accounts {
    fn default() -> Self {
        Self {
            report: driven::<table::Account>(),
            held: Mutex::default(),
            owed: Mutex::default(),
        }
    }
}

fn held() -> Arc<Accounts> {
    shed_core::host::own()
}

fn facts(a: &Account, moved: bool) -> Vec<Fact> {
    let signed_in = a.flow.as_ref().is_some_and(|f| f.state != State::SignedOut);
    let mut facts = vec![
        if signed_in { Fact::In } else { Fact::Out },
        if a.limited_until.is_some() {
            Fact::Limited
        } else {
            Fact::Reset
        },
    ];
    if moved {
        facts.push(Fact::Moved);
    }
    facts
}

pub(crate) fn read(reg: &Registry, accounts: &mut [Account], now: u64) {
    let keys = Keys::beside(&reg.path);
    for a in accounts {
        let id = format!("{}/{}", a.provider, a.name);
        let moved = a.runs == 0 && keys.auto_on(&a.provider, &a.name).is_empty();
        let driven = Arc::clone(
            lock(&held().held)
                .entry(id.clone())
                .or_insert_with(|| Arc::new(Driven::new(&held().report, now))),
        );
        for fact in facts(a, moved) {
            if let Some(action) = driven.on(fact, now) {
                lock(&held().owed).push((id.clone(), action));
            }
        }
        a.flow = Some(driven.kept());
    }
}

pub(crate) fn tick(now: u64) {
    let all: Vec<_> = (lock(&held().held).iter())
        .map(|(id, d)| (id.clone(), Arc::clone(d)))
        .collect();
    for (id, driven) in all {
        if let Some(action) = driven.tick(now) {
            lock(&held().owed).push((id, action));
        }
    }
}

pub(crate) fn resume(kept: &FlowReport) {
    *lock(&held().report) = kept.clone();
}

pub(crate) fn report() -> FlowReport {
    let subjects = u64::try_from(lock(&held().held).len()).unwrap_or(u64::MAX);
    FlowReport {
        subjects,
        ..lock(&held().report).clone()
    }
}

pub(crate) async fn act(registry: &Shared, links: &Links) {
    let owed = std::mem::take(&mut *lock(&held().owed));
    for (id, action) in owed {
        match action {
            Action::Switch => switch(registry, links, &id).await,
        }
    }
}

async fn switch(registry: &Shared, links: &Links, id: &str) {
    let Some((agent, name)) = id.split_once('/') else {
        return;
    };
    let Some(provider) = crate::proxy::record(registry, agent) else {
        return;
    };
    let state = lock(registry).path.clone();
    let (keys, store) = (Keys::beside(&state), Store::beside(&state));
    for terminal in keys.auto_on(agent, name) {
        let Ok(to) = crate::proxy::pick(registry, &store, &provider, Some(name)) else {
            return;
        };
        keys.repoint(&terminal, &to);
        let kind = EventKind::Account {
            account: to,
            was: Some(name.to_owned()),
            why: "limit".to_owned(),
        };
        lock(registry).events.push(Event {
            seq: 0,
            name: terminal.clone(),
            labels: BTreeMap::new(),
            parent: None,
            kind,
            replay: false,
        });
        crate::proxy::go_on(links, &terminal).await;
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use shed_accounts::check;
    use shed_proto::{AccountAdd, EventsParams, Provider};

    use super::*;

    async fn limit(registry: &Shared, p: &Provider, until: u64) -> Account {
        let store = Store::beside(&lock(registry).path);
        let a = check::limit(&store, p, "a", Some(until), None)
            .await
            .unwrap();
        let mut one = [a];
        read(&lock(registry), &mut one, 0);
        let [a] = one;
        a
    }

    #[tokio::test]
    async fn a_limit_with_nowhere_to_go_is_stuck_no_switch_and_with_a_spare_its_auto_run_moves() {
        let dir = crate::temp_dir("flows-account");
        let providers = dir.join("providers");
        std::fs::create_dir_all(&providers).unwrap();
        let record = "id = \"capped\"\nagent = \"capped\"\nconfig_dir_var = \"CAPPED_HOME\"\n";
        std::fs::write(providers.join("capped.toml"), record).unwrap();
        let state = dir.join("state.json");
        let reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).unwrap();
        let records = crate::accounts::records_in(&reg.providers);
        let p = records.into_iter().find(|r| r.agent == "capped").unwrap();
        let registry = Arc::new(Mutex::new(reg));
        let (store, keys) = (Store::beside(&state), Keys::beside(&state));
        let token = dir.join("token");
        std::fs::write(&token, "tok").unwrap();
        std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
        let add = |name: &str| {
            let add = AccountAdd {
                provider: "capped".into(),
                name: name.into(),
                token_file: Some(token.clone()),
                ..AccountAdd::default()
            };
            store.add(&p, &add).unwrap();
        };
        add("a");
        keys.mint(("box/l", "rl"), ("capped", "a"), true).unwrap();
        let links = Links::default();
        let later = shed_core::clock::unix_now() + 3600;
        let a = limit(&registry, &p, later).await;
        let flow = a.flow.unwrap();
        assert_eq!((flow.state, flow.row.as_str()), (State::AtLimit, "A4"));
        let mut tries = Vec::new();
        for now in 0..=100 {
            tick(now);
            let owed = lock(&held().owed).iter().any(|(id, _)| id == "capped/a");
            if owed {
                tries.push(now);
            }
            act(&registry, &links).await;
        }
        assert_eq!(tries, [0, 30, 60]);
        assert_eq!(keys.auto_on("capped", "a"), ["box/l"], "nowhere to go");
        let a = limit(&registry, &p, later).await.flow.unwrap();
        assert_eq!(a.state, State::AtLimit);
        assert_eq!(
            a.stuck.map(|s| (s.why, s.row)),
            Some(("no-switch".into(), "A4".into()))
        );
        assert_eq!(limit(&registry, &p, 1).await.flow.unwrap().row, "A7");
        add("b");
        let mut seen = lock(&registry).events.subscribe(EventsParams {
            since: Some(0),
            ..EventsParams::default()
        });
        let a = limit(&registry, &p, later).await.flow.unwrap();
        assert_eq!((a.state, a.row.as_str()), (State::AtLimit, "A4"));
        act(&registry, &links).await;
        assert_eq!(keys.auto_on("capped", "b"), ["box/l"]);
        let moved = seen.events().into_iter().map(|e| (e.name, e.kind));
        let moved: Vec<_> = moved.collect();
        let want = EventKind::Account {
            account: "b".into(),
            was: Some("a".into()),
            why: "limit".into(),
        };
        assert_eq!(moved, [("box/l".to_owned(), want)]);
        let a = limit(&registry, &p, later).await;
        let flow = a.flow.unwrap();
        assert_eq!((flow.state, flow.row.as_str()), (State::Switched, "A6"));
    }
}
