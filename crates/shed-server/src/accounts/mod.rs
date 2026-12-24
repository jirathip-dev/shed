mod beat;
pub(crate) mod cli;
mod login;
mod moves;
mod usage;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use shed_accounts::{Store, check, choice, store};
use shed_core::clock;

pub(crate) use beat::{beat, noted, reported};
pub(crate) use login::{answer, login};
pub(crate) use moves::moves;
pub(crate) use usage::{quota, spent};

use crate::call::{Call, blocking};
use crate::proto::{Account, ErrorCode, Provider, RpcError};
use crate::registry::Registry;
use crate::{lock, providers};

#[derive(Default)]
struct Probing(Mutex<BTreeSet<String>>);

pub(crate) async fn open(cx: &Call<'_>, provider: &str) -> Result<(Store, Provider), RpcError> {
    let all = records(cx).await?;
    let found = all.into_iter().find(|p| p.agent == provider);
    let why = format!("no provider {provider} with a config folder variable or a balance probe");
    let provider = found.ok_or_else(|| RpcError::new(ErrorCode::NoAccount, why))?;
    Ok((store(cx), provider))
}

pub(crate) fn home() -> PathBuf {
    crate::config::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub(crate) fn store(cx: &Call<'_>) -> Store {
    Store::beside(&lock(cx.registry).path)
}

pub(crate) async fn records(cx: &Call<'_>) -> Result<Vec<Provider>, RpcError> {
    let dir = lock(cx.registry).providers.clone();
    blocking(move || records_in(&dir)).await
}

pub(crate) fn records_in(dir: &Path) -> Vec<Provider> {
    let catalog = providers::Catalog::load(dir).0;
    let held = catalog.iter().map(|e| &e.provider);
    let held = held.filter(|p| p.config_dir_var.is_some() || p.balance.is_some());
    held.cloned()
        .map(|mut p| {
            cli::discover(&p.agent, &mut p.env);
            p
        })
        .collect()
}

pub(crate) fn flowed(reg: &Registry, provider: &Provider, accounts: Vec<Account>) -> Vec<Account> {
    let runs = reg.run_counts(&provider.id);
    let mut all: Vec<_> = (accounts.into_iter())
        .map(|account| Account {
            runs: runs.get(account.name.as_str()).copied().unwrap_or(0),
            ..account
        })
        .collect();
    crate::flows::account::read(reg, &mut all, clock::unix_now());
    all
}

pub(crate) fn listed(reg: &Registry, provider: &Provider, accounts: Vec<Account>) -> Vec<Account> {
    let month = check::month();
    let mut shown: Vec<_> = (flowed(reg, provider, accounts).into_iter())
        .map(|account| Account {
            login: login_running(reg, &account.provider, &account.name),
            spend: account.spend.filter(|s| s.month == month),
            ..account
        })
        .collect();
    let (now, probing) = (clock::unix_now(), shed_core::host::own::<Probing>());
    choice::rank(&mut shown, now);
    for a in shown.iter().filter(|a| check::stale(provider, a, now)) {
        let key = format!("{}/{}", a.provider, a.name);
        if !lock(&probing.0).insert(key.clone()) {
            continue;
        }
        let (store, provider, name) = (Store::beside(&reg.path), provider.clone(), a.name.clone());
        let probing = std::sync::Arc::clone(&probing);
        tokio::spawn(async move {
            check::status(&store, &provider, &name, &home()).await.ok();
            lock(&probing.0).remove(&key);
        });
    }
    shown
}

pub(crate) fn login_running(reg: &Registry, provider: &str, name: &str) -> Option<String> {
    let terminal = store::login_terminal(provider, name);
    let running = reg.get(&terminal).is_ok_and(|t| t.live());
    running.then_some(terminal)
}

pub(crate) fn shown(reg: &Registry, id: &str, account: Account) -> Account {
    let mut one = [Account {
        login: login_running(reg, &account.provider, &account.name),
        runs: reg.runs(id, &account.name),
        spend: account.spend.filter(|s| s.month == check::month()),
        ..account
    }];
    crate::flows::account::read(reg, &mut one, clock::unix_now());
    let [account] = one;
    account
}
