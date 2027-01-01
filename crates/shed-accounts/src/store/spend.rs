use shed_proto::{Money, Provider, RpcError, Spend, SpendSource, Tokens};

use super::{Fact, Store};

pub(super) fn total(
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
        let fact = Fact::Spent {
            agent: agent.to_owned(),
            day: day.to_owned(),
            tokens,
            cost,
            monthly: provider.config_dir_var.is_none(),
        };
        self.learn(provider, name, id, fact)
    }
}
