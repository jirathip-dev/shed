use shed_proto::{Cost, Money, Provider, RpcError, Spend, SpendSource, Tokens};

use super::{Store, Used};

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

impl Store {
    /// Adds `agent`'s `tokens` costing `cost` on `day` (`YYYY-MM-DD`) to the account's day and, for an API-key account, its month.
    pub fn spent(
        &self,
        provider: &Provider,
        name: &str,
        (agent, day): (&str, &str),
        tokens: Tokens,
        cost: Option<Money>,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let key = format!("{}/{name}", provider.agent);
        let month = crate::check::month_of(day);
        let key_only = provider.config_dir_var.is_none();
        self.update(|all| {
            let reading = all.entry(key).or_default();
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

    pub fn fell(
        &self,
        provider: &Provider,
        name: &str,
        month: &str,
        drop: Money,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let fell = &mut all.entry(key).or_default().fell;
            let none = Tokens::default();
            total(fell, month, none, Some(drop), SpendSource::Balance);
        })
    }
}
