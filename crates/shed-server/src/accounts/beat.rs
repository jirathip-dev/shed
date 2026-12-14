use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

use shed_accounts::{Store, check};
use shed_core::clock;

use super::{flowed, home, listed, records_in};
use crate::call::blocking;
use crate::changes::Changes;
use crate::proto::{Account, Provider, TerminalInfo};
use crate::registry::Registry;
use crate::{Shared, lock, providers};

const BEAT: Duration = Duration::from_mins(1);

pub(crate) async fn noted(registry: &Shared, changes: &Changes) {
    let (dir, path) = {
        let reg = lock(registry);
        (reg.providers.clone(), reg.path.clone())
    };
    let read = move || {
        let store = Store::beside(&path);
        let all = records_in(&dir).into_iter().map(|r| (store.ls(&r), r));
        all.collect::<Vec<_>>()
    };
    let Ok(all) = blocking(read).await else {
        return;
    };
    let now = {
        let reg = lock(registry);
        let all = all.into_iter().flat_map(|(a, r)| flowed(&reg, &r, a));
        let state = |a: &Account| {
            a.flow
                .as_ref()
                .map_or(shed_proto::flow::account::State::SignedOut, |f| f.state)
        };
        all.map(|a| {
            let s = state(&a);
            ((a.provider, a.name), s)
        })
        .collect()
    };
    changes.accounts(now);
}

pub(crate) async fn beat(registry: Shared, changes: Arc<Changes>) {
    loop {
        tokio::time::sleep(BEAT).await;
        let (dir, path) = {
            let reg = lock(&registry);
            (reg.providers.clone(), reg.path.clone())
        };
        let store = Store::beside(&path);
        let read = move || {
            let store = Store::beside(&path);
            let all: Vec<_> = (records_in(&dir).into_iter())
                .map(|r| (store.ls(&r), r))
                .collect();
            warn_ending(&store, &all, clock::unix_now());
            all
        };
        let Ok(all) = blocking(read).await else {
            continue;
        };
        let home = home();
        for (accounts, record) in &all {
            for a in accounts {
                check::drift(&store, record, &a.name, &home).await.ok();
            }
        }
        {
            let reg = lock(&registry);
            for (accounts, record) in all {
                let runs = reg.run_counts(&record.id);
                let active: Vec<_> = accounts
                    .into_iter()
                    .filter(|a| runs.get(a.name.as_str()).copied().unwrap_or(0) > 0)
                    .collect();
                if !active.is_empty() {
                    listed(&reg, &record, active);
                }
            }
        }
        noted(&registry, &changes).await;
    }
}

fn warn_ending(store: &Store, all: &[(Vec<Account>, Provider)], now: u64) {
    for (accounts, record) in all {
        for a in accounts {
            if let Ok(Some(why)) = store.ending(record, &a.name, now) {
                writeln!(std::io::stderr(), "shed serve: {why}").ok();
            }
        }
    }
}

pub(crate) fn reported(reg: &Registry, info: &TerminalInfo, was: Option<&str>) {
    let report = info.reported.as_ref();
    let Some(report) = report.filter(|r| was != Some(r.state.as_str())) else {
        return;
    };
    let unauthed = report.state == "error"
        && (report.note.as_deref()).is_some_and(|n| n.starts_with(crate::lane::AUTH));
    if report.state != "rate-limited" && !unauthed {
        return;
    }
    let (Some(name), Some(id)) = (info.account.clone(), info.acp.as_deref()) else {
        return;
    };
    let catalog = providers::Catalog::load(&reg.providers).0;
    let Some(provider) = catalog
        .by_id(id)
        .filter(|p| p.config_dir_var.is_some())
        .cloned()
    else {
        return;
    };
    let now = clock::unix_now();
    let store = Store::beside(&reg.path);
    if unauthed {
        store.unauthed(&provider, &name, &info.name, now).ok();
        return;
    }
    let resets = (report.note.as_deref()).and_then(|n| crate::proto::when(n, now));
    tokio::spawn(async move { check::limit(&store, &provider, &name, resets).await.ok() });
}
