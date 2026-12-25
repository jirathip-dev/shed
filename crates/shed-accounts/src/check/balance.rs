use std::collections::BTreeMap;
use std::path::Path;

use shed_core::runner;
use shed_proto::{Balance, Money, Provider};

use super::{LIMIT, TIMEOUT};
use crate::proxy::{quoted, signed};
use crate::store::Store;
use crate::token::Token;

pub(super) fn fell(was: Option<&Balance>, now: Option<&Balance>) -> Option<Money> {
    let (was, now) = (was?, now?);
    (was.currency == now.currency && now.total < was.total).then(|| Money {
        amount: was.total - now.total,
        currency: now.currency.clone(),
    })
}

pub(super) enum Asked {
    Read(Balance),
    Refused,
    Failed,
}

pub(super) async fn balance(
    store: &Store,
    provider: &Provider,
    name: &str,
    now: u64,
) -> Option<Asked> {
    let probe = provider.balance.as_ref()?;
    let account = store.account(provider, name).ok()?;
    account.token.filter(|t| !t.rejected)?;
    let token = Token::read(&store.token_file(provider, name)).ok()?;
    let conf = format!("url = \"{}\"\n", quoted(&probe.url)) + &signed(&probe.auth, &token);
    drop(token);
    let cmd = ["curl", "-sS", "-K", "-", "-w", "\n%{http_code}"].map(str::to_owned);
    let env = BTreeMap::new();
    let ran = runner::exec(
        &cmd,
        Path::new("/"),
        &env,
        conf.into_bytes(),
        TIMEOUT,
        LIMIT,
    )
    .await;
    let out = ran.map(|(_, out, _)| out).unwrap_or_default();
    let out = String::from_utf8_lossy(&out).into_owned();
    let (body, code) = out.rsplit_once('\n').unwrap_or_default();
    if code == "401" {
        store.reject(provider, name).ok();
        return Some(Asked::Refused);
    }
    let read = provider.read_balance(body, now);
    Some(read.map_or(Asked::Failed, Asked::Read))
}
