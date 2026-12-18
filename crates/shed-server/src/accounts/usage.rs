use std::path::Path;

use serde_json::Value;
use shed_accounts::Store;
use shed_accounts::store::Reading;

use crate::proto::{AcpUsage, Money, RpcError, Tokens, Usage};
use crate::providers;

fn money(cost: Option<&Value>) -> Option<Money> {
    let cost = cost?;
    let currency = cost["currency"].as_str()?.to_owned();
    Some(Money {
        amount: cost["amount"].as_f64()?,
        currency,
    })
}

fn tokens_since(was: Tokens, now: Tokens) -> Tokens {
    let less = |w: u64, n: u64| n < w;
    let reset = less(was.input, now.input)
        || less(was.output, now.output)
        || less(was.cache_read, now.cache_read)
        || less(was.cache_write, now.cache_write);
    if reset {
        return now;
    }
    Tokens {
        input: now.input - was.input,
        cache_read: now.cache_read - was.cache_read,
        cache_write: now.cache_write - was.cache_write,
        output: now.output - was.output,
    }
}

fn cost_since(was: Option<Money>, now: Money) -> Money {
    match was {
        Some(w) if w.currency == now.currency && w.amount <= now.amount => Money {
            amount: now.amount - w.amount,
            ..now
        },
        _ => now,
    }
}

pub(crate) fn spent(
    providers: &Path,
    path: &Path,
    (acp, name): (&str, &str),
    was: Option<&AcpUsage>,
    now: &AcpUsage,
    day: &str,
) -> Result<(), RpcError> {
    let catalog = providers::Catalog::load(providers).0;
    let Some(provider) = catalog.by_id(acp) else {
        return Ok(());
    };
    let total = |u: Option<&AcpUsage>| u.and_then(|u| u.total).unwrap_or_default();
    let tokens = tokens_since(total(was), total(Some(now)));
    let paid =
        money(now.cost.as_ref()).map(|c| cost_since(money(was.and_then(|w| w.cost.as_ref())), c));
    let cost = paid.or_else(|| provider.price.as_ref().map(|p| p.of(tokens)));
    if tokens == Tokens::default() && cost.as_ref().is_none_or(|c| c.amount <= 0.0) {
        return Ok(());
    }
    Store::beside(path).spent(provider, name, (acp, day), tokens, cost)
}

pub(crate) fn quota(
    providers: &Path,
    path: &Path,
    (acp, name): (&str, &str),
    usage: Usage,
) -> Result<(), RpcError> {
    let catalog = providers::Catalog::load(providers).0;
    let Some(provider) = catalog.by_id(acp).filter(|p| p.config_dir_var.is_some()) else {
        return Ok(());
    };
    let store = Store::beside(path);
    let old = store.reading(provider, name);
    let reading = Reading {
        usage: Some(shed_accounts::check::merge_usage(old.usage, usage)),
        ..old
    };
    store.keep(provider, name, reading)
}
