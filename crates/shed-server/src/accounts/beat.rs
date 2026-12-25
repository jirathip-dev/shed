use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

use shed_accounts::{Store, check};
use shed_core::clock;
use shed_host::cloud::split_kept;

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
        shed_core::clock::rest(BEAT).await;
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

pub(crate) fn reported(registry: &Shared, reg: &Registry, info: &TerminalInfo, was: Option<&str>) {
    drop(record_reported(registry, reg, info, was));
}

fn record_reported(
    registry: &Shared,
    reg: &Registry,
    info: &TerminalInfo,
    was: Option<&str>,
) -> Option<tokio::task::JoinHandle<()>> {
    let report = info.reported.as_ref();
    let report = report.filter(|r| was != Some(r.state.as_str()))?;
    let unauthed = report.state == "error"
        && (report.note.as_deref()).is_some_and(|n| n.starts_with(crate::lane::AUTH));
    if report.state != "rate-limited" && !unauthed {
        return None;
    }
    let id = info.acp.as_deref()?;
    let catalog = providers::Catalog::load(&reg.providers).0;
    let mut provider = catalog
        .by_id(id)
        .filter(|p| p.config_dir_var.is_some())
        .cloned()?;
    let name = info
        .account
        .clone()
        .unwrap_or_else(|| shed_accounts::store::DEFAULT.to_owned());
    let now = clock::unix_now();
    let store = Store::beside(&reg.path);
    if unauthed {
        store.unauthed(&provider, &name, &info.name, now).ok();
        return None;
    }
    let (own, _) = split_kept(report.note.as_deref());
    let note = own.map(str::to_owned);
    let resets = note.as_deref().and_then(|n| crate::proto::when(n, now));
    let registry = Arc::clone(registry);
    Some(tokio::spawn(async move {
        let Ok(provider) = blocking(move || {
            shed_host::accounts::cli::discover(&provider.agent, &mut provider.env);
            provider
        })
        .await
        else {
            return;
        };
        let limited = check::limit(&store, &provider, &name, resets, note.as_deref()).await;
        if let Ok(account) = limited {
            super::flowed(&lock(&registry), &provider, vec![account]);
        }
    }))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use shed_accounts::Store;
    use shed_proto::flow::account::State;
    use shed_proto::{Reported, TerminalInfo};

    use super::{record_reported, reported};
    use crate::lock;
    use crate::registry::Registry;

    #[tokio::test]
    async fn reported_auth_and_limit_update_default_account_fields() {
        let dir = crate::temp_dir("beat-reported");
        let providers = dir.join("providers");
        std::fs::create_dir_all(&providers).expect("mkdir");
        let record = "id = \"capped\"\nagent = \"capped\"\nconfig_dir_var = \"CAPPED_HOME\"\n";
        std::fs::write(providers.join("capped.toml"), record).expect("write");
        let state = dir.join("state.json");
        let reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).expect("load");
        let registry = Arc::new(Mutex::new(reg));
        let provider = crate::accounts::records_in(&providers)
            .into_iter()
            .find(|r| r.agent == "capped")
            .expect("provider");
        let store = Store::beside(&state);

        let mut info: TerminalInfo = serde_json::from_value(serde_json::json!({
            "name": "s1",
            "labels": {},
            "cwd": "/",
            "cmd": [],
            "keep": false,
            "flow": {"state": "running", "since": 0, "row": "T4"},
            "exit": null,
            "pid": null,
            "acp": "capped",
        }))
        .expect("terminal");
        info.reported = Some(Reported {
            state: "rate-limited".into(),
            note: Some("Dec 23 at 8am (UTC+7)".into()),
            ..Reported::default()
        });
        let noted = record_reported(&registry, &lock(&registry), &info, None);
        noted.expect("spawned").await.expect("join");
        let account = store.account(&provider, "default").expect("account");
        assert_eq!(account.flow.as_ref().map(|f| f.state), Some(State::AtLimit));
        assert!(account.limited_until.is_some());
        assert_eq!(account.line, "resets Dec 23 at 8am (UTC+7)");

        info.reported = Some(Reported {
            state: "error".into(),
            note: Some(format!("{}Please sign in again", crate::lane::AUTH)),
            ..Reported::default()
        });
        reported(&registry, &lock(&registry), &info, Some("rate-limited"));
        let account = store.account(&provider, "default").expect("account");
        assert_eq!(
            account.flow.as_ref().map(|f| f.state),
            Some(State::SignedOut)
        );
        assert!(
            account.line.contains("auth required (session s1"),
            "{}",
            account.line
        );
    }
}
