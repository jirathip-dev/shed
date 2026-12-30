mod beat;
mod login;
mod moves;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use tokio::sync::OwnedMutexGuard;
use tokio::task::JoinHandle;

use shed_accounts::{Store, check, choice, store};
use shed_core::clock;

pub(crate) use beat::{beat, noted, reported};
pub(crate) use login::{answer, login};
pub(crate) use moves::moves;
pub(crate) use shed_host::accounts::{home, quota, records_in, spent};

use crate::call::{Call, blocking};
use crate::lock;
use crate::proto::{Account, ErrorCode, Provider, RpcError};
use crate::registry::Registry;

#[derive(Default)]
struct Probing(Mutex<BTreeSet<String>>);

#[derive(Default)]
struct Changing(Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>);

pub(crate) async fn alone(provider: &str, name: &str) -> OwnedMutexGuard<()> {
    let changing = shed_core::host::own::<Changing>();
    let account = {
        let mut all = lock(&changing.0);
        Arc::clone(all.entry(format!("{provider}/{name}")).or_default())
    };
    account.lock_owned().await
}

pub(crate) async fn open(cx: &Call<'_>, provider: &str) -> Result<(Store, Provider), RpcError> {
    let all = records(cx).await?;
    let found = all.into_iter().find(|p| p.agent == provider);
    let why = format!("no provider {provider} with a config folder variable or a balance probe");
    let provider = found.ok_or_else(|| RpcError::new(ErrorCode::NoAccount, why))?;
    Ok((store(cx), provider))
}

pub(crate) fn store(cx: &Call<'_>) -> Store {
    Store::beside(&lock(cx.registry).path)
}

pub(crate) async fn records(cx: &Call<'_>) -> Result<Vec<Provider>, RpcError> {
    let dir = lock(cx.registry).providers.clone();
    blocking(move || records_in(&dir)).await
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
    choice::rank(&mut shown, clock::unix_now());
    drop(refresh(reg, provider, &shown));
    shown
}

fn refresh(reg: &Registry, provider: &Provider, accounts: &[Account]) -> Vec<JoinHandle<()>> {
    let (now, probing) = (clock::unix_now(), shed_core::host::own::<Probing>());
    let mut checks = Vec::new();
    let stale = accounts.iter().filter(|a| {
        check::stale(provider, a, now) && login_running(reg, &a.provider, &a.name).is_none()
    });
    for a in stale {
        let key = format!("{}/{}", a.provider, a.name);
        if !lock(&probing.0).insert(key.clone()) {
            continue;
        }
        let (store, provider, name) = (Store::beside(&reg.path), provider.clone(), a.name.clone());
        let probing = Arc::clone(&probing);
        checks.push(tokio::spawn(async move {
            check::status(&store, &provider, &name, &home()).await.ok();
            lock(&probing.0).remove(&key);
        }));
    }
    checks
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
