use shed_proto::{Balance, Money, Provider};

use super::{LIMIT, TIMEOUT, exec, month};
use crate::proxy::{quoted, signed};
use crate::store::{Asked, Began};

pub(crate) fn fell(was: Option<&Balance>, now: &Balance) -> Option<Money> {
    let was = was.filter(|w| w.currency == now.currency)?;
    let amount = was.total - now.total;
    (amount > 0.0 && amount.is_finite()).then(|| Money {
        amount,
        currency: now.currency.clone(),
    })
}

pub(super) async fn balance(provider: &Provider, began: &Began) -> Option<Asked> {
    let probe = provider.balance.as_ref()?;
    let token = began.key.as_ref()?;
    let conf = format!("url = \"{}\"\n", quoted(&probe.url)) + &signed(&probe.auth, token);
    let cmd = ["curl", "-sS", "-K", "-", "-w", "\n%{http_code}"].map(str::to_owned);
    let ran = exec(&cmd, conf.into_bytes(), TIMEOUT, LIMIT).await;
    let out = ran.map(|(_, out, _)| out).unwrap_or_default();
    let out = String::from_utf8_lossy(&out).into_owned();
    let (body, code) = out.rsplit_once('\n').unwrap_or_default();
    if code == "401" {
        return Some(Asked::Refused);
    }
    let read = provider.read_balance(body, began.at);
    Some(read.map_or(Asked::Failed, |b| Asked::Read(b, month())))
}
