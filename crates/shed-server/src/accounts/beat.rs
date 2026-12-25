use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

use shed_accounts::{Store, check};
use shed_core::clock;
use shed_host::cloud::split_kept;
use tokio::task::JoinHandle;

use super::{flowed, home, records_in, refresh};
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
        drop(round(&registry, &changes).await);
    }
}

async fn round(registry: &Shared, changes: &Changes) -> Vec<JoinHandle<()>> {
    let (dir, path) = {
        let reg = lock(registry);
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
        return Vec::new();
    };
    let home = home();
    for (accounts, record) in &all {
        for a in accounts {
            check::drift(&store, record, &a.name, &home).await.ok();
        }
    }
    let checks = {
        let reg = lock(registry);
        let stale = all.iter().flat_map(|(a, r)| refresh(&reg, r, a));
        stale.collect()
    };
    noted(registry, changes).await;
    checks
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
) -> Option<JoinHandle<()>> {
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
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use shed_accounts::Store;
    use shed_core::clock::Hands;
    use shed_core::host::{self, Host};
    use shed_proto::flow::account::State;
    use shed_proto::{Reported, TerminalInfo};

    use super::{record_reported, reported, round};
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

    const USAGE: &str = "[usage]\ncommand = 'echo Session: 40% used'\nfresh = 300\nhold = 3600\n\
                         [[usage.windows]]\nid = \"5h\"\nline = \"Session:\"\nused = \"% used\"\n\
                         resets = \"resets \"\n";
    const BALANCE: &str = "[balance]\nurl = \"file:///nowhere\"\nauth = \"A: {token}\"\n\
                           currency = [\"c\"]\ntotal = [\"t\"]\nfresh = 600\n";

    fn records(dir: &Path, bin: &Path) -> Vec<shed_proto::Provider> {
        std::fs::create_dir_all(dir).expect("providers");
        std::fs::create_dir_all(bin).expect("bin");
        for (id, probe) in [
            ("by-usage", USAGE),
            ("by-balance", BALANCE),
            ("by-status", ""),
        ] {
            let text = format!(
                "id = \"{id}\"\nagent = \"{id}\"\nconfig_dir_var = \"BY_HOME\"\n\
                 status = 'echo x >> \"$BY_HOME/checks\"; test -f \"$BY_HOME/in\"'\n{probe}"
            );
            std::fs::write(dir.join(format!("{id}.toml")), text).expect("record");
        }
        let (ours, others): (Vec<_>, Vec<_>) = (crate::accounts::records_in(dir).into_iter())
            .partition(|r| r.agent.starts_with("by-"));
        for other in others {
            let stub = bin.join(&other.agent);
            std::fs::write(&stub, "#!/bin/sh\nexit 1\n").expect("stub");
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&stub, mode).expect("chmod");
        }
        ours
    }

    #[test]
    fn the_beat_checks_a_signed_out_account_with_no_session_and_no_call() {
        let dir = crate::temp_dir("beat-again");
        let (home, bin, hands) = (dir.join("home"), dir.join("bin"), Hands::default());
        std::fs::create_dir_all(&home).expect("home");
        let vars = BTreeMap::from([
            ("HOME".into(), home.into()),
            (
                "PATH".into(),
                format!("{}:/usr/bin:/bin", bin.display()).into(),
            ),
        ]);
        let host = Host::new(vars, ("".into(), "/".into()), Some(hands.clone()));
        host::within(Some(host), || {
            let mut runtime = tokio::runtime::Builder::new_current_thread();
            let runtime = host::share(runtime.enable_all()).build().expect("runtime");
            runtime.block_on(async {
                let state = dir.join("state.json");
                let reg = Registry::load(&state, Path::new("shed.sock"), Vec::new()).expect("load");
                let records = records(&reg.providers, &bin);
                assert_eq!(records.len(), 3);
                let (registry, store) = (Arc::new(Mutex::new(reg)), Store::beside(&state));
                let folders: Vec<_> = (records.iter())
                    .map(|p| {
                        let add = shed_proto::AccountAdd {
                            provider: p.agent.clone(),
                            name: "work".into(),
                            ..shed_proto::AccountAdd::default()
                        };
                        store.add(p, &add).expect("added").folder.expect("folder")
                    })
                    .collect();
                let changes = crate::changes::Changes::default();
                let beat = async |after: u64| {
                    hands.jump(Duration::from_secs(after));
                    for check in round(&registry, &changes).await {
                        check.await.expect("checked");
                    }
                };
                let are = |want: State, checks: usize| {
                    for (p, folder) in records.iter().zip(&folders) {
                        let a = store.account(p, "work").expect("account");
                        assert_eq!(a.flow.map(|f| f.state), Some(want), "{}", p.agent);
                        let ran = std::fs::read_to_string(folder.join("checks")).expect("checks");
                        assert_eq!(ran.lines().count(), checks, "{}", p.agent);
                    }
                };
                beat(60).await;
                are(State::SignedOut, 1);
                beat(60).await;
                are(State::SignedOut, 1);
                for folder in &folders {
                    std::fs::write(folder.join("in"), "").expect("a login elsewhere");
                }
                beat(1800).await;
                are(State::SignedIn, 2);
                for p in &records {
                    let now = shed_core::clock::unix_now();
                    store.unauthed(p, "work", "s", now).expect("marked");
                }
                beat(30).await;
                are(State::SignedOut, 2);
                beat(30).await;
                are(State::SignedIn, 3);
            });
        });
    }
}
