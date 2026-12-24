use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use shed_accounts::Store;

use crate::call::blocking;
use crate::models::load;
use crate::proto::{Account, DriverKind, RunParams};
use crate::{Shared, lock};
use shed_proto::flow::account::State::SignedIn;

const DAY: Duration = Duration::from_hours(24);
const STALE_MS: u64 = 86_400_000;
const LOOK: Duration = Duration::from_millis(200);
const LOOKS: u32 = 600;
const SOURCE: &str = "models-probe";
const FAILED: [&str; 2] = ["error", "rate-limited"];

pub(crate) async fn daily(registry: Shared, config: PathBuf) {
    loop {
        pass(&registry, &config).await;
        shed_core::clock::rest(DAY).await;
    }
}

async fn pass(registry: &Shared, config: &Path) {
    let (held, config) = (Arc::clone(registry), config.to_owned());
    let now = shed_core::clock::unix_ms();
    let found = blocking(move || due(&held, &config, now)).await;
    for (agent, account) in found.unwrap_or_default() {
        if let Err(why) = probe(registry, &agent, &account).await {
            let line = format!("shed serve: models probe {agent}/{account}: {why}");
            writeln!(std::io::stderr(), "{line}").ok();
        }
    }
}

fn due(registry: &Shared, config: &Path, now: u64) -> Vec<(String, String)> {
    if !crate::config::models_probe(config) {
        return Vec::new();
    }
    let (state, providers) = {
        let reg = lock(registry);
        (reg.path.clone(), reg.providers.clone())
    };
    let (state, providers) = (state.as_path(), providers.as_path());
    let installed = crate::agents::list(state).unwrap_or_default();
    let kept = load(state);
    let fresh = |agent: &str, account: &str| {
        kept.iter().any(|k| {
            k.agent == agent && k.account == account && now.saturating_sub(k.seen) < STALE_MS
        })
    };
    let store = Store::beside(state);
    let records = crate::accounts::records_in(providers).into_iter();
    let records = records.filter(|r| r.driver != DriverKind::Stream || r.stream.is_none());
    let records = records.filter(|r| installed.iter().any(|a| a.id == r.id));
    let ready = records.flat_map(|r| {
        let accounts = crate::accounts::flowed(&lock(registry), &r, store.ls(&r)).into_iter();
        let signed_in = |a: &Account| a.flow.as_ref().is_some_and(|f| f.state == SignedIn);
        let accounts = accounts.filter(signed_in);
        accounts.map(move |a| (r.id.clone(), a.name))
    });
    let mut due: Vec<_> = ready.filter(|(g, a)| !fresh(g, a)).collect();
    due.sort();
    due
}

async fn probe(registry: &Shared, agent: &str, account: &str) -> Result<(), String> {
    let scratch = lock(registry).path.with_file_name(SOURCE);
    let cwd = scratch.join(format!("{agent}-{account}"));
    fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    let p = RunParams {
        acp: Some(agent.to_owned()),
        account: Some(account.to_owned()),
        cwd,
        no_default_mcp: true,
        ..RunParams::default()
    };
    let started = lock(registry).run(p, SOURCE);
    let reported = match started {
        Ok(info) => {
            if let Some(term) = lock(registry).fresh(&info.name) {
                crate::serve::watch(registry, term);
            }
            let reported = seen(registry, &info.name).await;
            close(registry, &info.name).await;
            reported
        }
        Err(e) => Err(e.message),
    };
    fs::remove_dir_all(&scratch).ok();
    reported
}

async fn seen(registry: &Shared, name: &str) -> Result<(), String> {
    for _ in 0..LOOKS {
        let info = lock(registry).get(name).map_err(|e| e.message)?;
        let session = info.session.as_ref();
        if session.is_some_and(|s| s.driver == "acp" && !s.models.is_empty()) {
            return Ok(());
        }
        let failed = (info.reported.as_ref()).is_some_and(|r| FAILED.contains(&r.state.as_str()));
        if failed || !info.live() {
            let why = info.reported.and_then(|r| r.note);
            return Err(why.unwrap_or_else(|| "it ended before it reported models".to_owned()));
        }
        shed_core::clock::rest(LOOK).await;
    }
    Err("it reported no models in 120 s".to_owned())
}

async fn close(registry: &Shared, name: &str) {
    crate::serve::kill(registry, name).await.ok();
    let removed = lock(registry).rm(name);
    if let Ok((info, files)) = removed {
        blocking(files).await.ok();
        let hooks = lock(registry).hooks();
        blocking(move || hooks.map(|h| (h.close)(&info))).await.ok();
    }
}

#[cfg(test)]
mod tests;
