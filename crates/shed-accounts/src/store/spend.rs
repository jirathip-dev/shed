use shed_proto::{Balance, Cost, Money, Provider, RpcError, Spend, SpendSource, Tokens};

use super::{Reading, Store, Used};

fn total(
    slot: &mut Option<Spend>,
    month: &str,
    tokens: Tokens,
    cost: Option<Money>,
    source: SpendSource,
) {
    *slot = Some(match slot.take() {
        Some(s) => s.plus(month, tokens, cost),
        None => Spend::new(month, tokens, cost, source),
    });
}

impl Reading {
    pub(crate) fn balanced(&mut self, now: Balance, month: &str) {
        if !now.total.is_finite() {
            return;
        }
        let was = self.balance.as_ref().filter(|w| w.currency == now.currency);
        let amount = was.map_or(0.0, |w| w.total - now.total);
        if amount > 0.0 && amount.is_finite() {
            let drop = Money {
                amount,
                currency: now.currency.clone(),
            };
            let (none, source) = (Tokens::default(), SpendSource::Balance);
            total(&mut self.fell, month, none, Some(drop), source);
        }
        self.balance = Some(now);
    }
}

impl Store {
    /// Adds `agent`'s `tokens` costing `cost` on `day` (`YYYY-MM-DD`) to the day of the account with `id` and, for an API-key account, its month.
    pub fn spent(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        (agent, day): (&str, &str),
        tokens: Tokens,
        cost: Option<Money>,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let month = crate::check::month_of(day);
        let key_only = provider.config_dir_var.is_none();
        self.update_of(provider, name, id, |reading| {
            let used = reading.daily.entry(day.to_owned()).or_default();
            let was = used.remove(agent);
            let now = match was {
                Some(u) => Used {
                    tokens: u.tokens.plus(tokens),
                    cost: u.cost.plus(cost.clone()),
                },
                None => Used {
                    tokens,
                    cost: Cost::of(cost.clone()),
                },
            };
            used.insert(agent.to_owned(), now);
            if key_only {
                total(&mut reading.spend, month, tokens, cost, SpendSource::Usage);
            }
        })
    }
}
