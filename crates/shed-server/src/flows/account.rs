use std::collections::BTreeMap;
use std::sync::Arc;

use shed_accounts::Store;
use shed_accounts::keys::Keys;
use shed_proto::flow::account::{self as table, Action, Fact, State};
use shed_proto::{Account, Event, EventKind};

use super::{Fold, placed};
use crate::links::Links;
use crate::registry::Registry;
use crate::{Shared, lock};

pub(super) fn held() -> Arc<Fold<table::Account>> {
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
        let driven = held().subject(&id, || placed(State::SignedOut, now));
        for fact in facts(a, moved) {
            held().on(&id, &driven, fact, now);
        }
        a.flow = Some(driven.kept());
    }
}

pub(crate) async fn act(registry: &Shared, links: &Links) {
    for (id, action) in held().owed() {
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
        if lock(registry).account_moved(&terminal, name, &to) {
            crate::proxy::go_on(registry, links, &terminal).await;
            continue;
        }
        let kind = EventKind::Account {
            account: to,
            account_id: None,
            was: Some(name.to_owned()),
            why: "limit".to_owned(),
        };
        lock(registry).log.events.push(
            Event {
                seq: 0,
                name: terminal.clone(),
                labels: BTreeMap::new(),
                parent: None,
                kind,
                replay: false,
            },
            false,
        );
        crate::proxy::go_on(registry, links, &terminal).await;
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use shed_accounts::check;
    use shed_accounts::store::Reading;
    use shed_proto::{AccountAdd, EventsParams, Provider};

    use super::*;

    async fn limit(registry: &Shared, p: &Provider, until: u64) -> Account {
        let store = Store::beside(&lock(registry).path);
        let id = store.reading(p, "a").id;
        let a = check::limit(&store, p, ("a", id.as_deref()), Some(until), None)
            .await
            .unwrap();
        stepped(registry, a)
    }

    fn stepped(registry: &Shared, a: Account) -> Account {
        let mut one = [a];
        read(&lock(registry), &mut one, 0);
        let [a] = one;
        a
    }

    fn run_out(registry: &Shared, p: &Provider) -> Account {
        let store = Store::beside(&lock(registry).path);
        let past = Reading {
            limited_until: Some(1),
            ..store.reading(p, "a")
        };
        store.keep(p, "a", past).unwrap();
        stepped(registry, store.account(p, "a").unwrap())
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
            held().tick(now, |_, _| {});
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
        assert_eq!(run_out(&registry, &p).flow.unwrap().row, "A7");
        add("b");
        let mut seen = lock(&registry).log.events.subscribe(EventsParams {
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
            account_id: None,
            was: Some("a".into()),
            why: "limit".into(),
        };
        assert_eq!(moved, [("box/l".to_owned(), want)]);
        let a = limit(&registry, &p, later).await;
        let flow = a.flow.unwrap();
        assert_eq!((flow.state, flow.row.as_str()), (State::Switched, "A6"));
    }
}
