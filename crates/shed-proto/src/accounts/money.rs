#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Tokens;

/// What a million tokens of each kind cost, for agents whose usage carries no cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// Its currency.
    pub currency: String,
    /// Input tokens neither read from nor written to the prompt cache.
    pub input: f64,
    /// Input tokens read from the prompt cache.
    pub cache_read: f64,
    /// Input tokens written to the prompt cache.
    pub cache_write: f64,
    /// Output tokens.
    pub output: f64,
}

impl Eq for Price {}

impl Price {
    /// What `tokens` cost.
    #[must_use]
    pub fn of(&self, tokens: Tokens) -> Money {
        let m = |n: u64, per: f64| f64::from(u32::try_from(n).unwrap_or(u32::MAX)) * per / 1e6;
        let amount = m(tokens.input, self.input)
            + m(tokens.cache_read, self.cache_read)
            + m(tokens.cache_write, self.cache_write)
            + m(tokens.output, self.output);
        Money {
            amount,
            currency: self.currency.clone(),
        }
    }
}

/// An amount in a currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Money {
    /// The amount.
    pub amount: f64,
    /// Its currency.
    pub currency: String,
}

/// A cost: an amount, or `"unknown"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(untagged)]
pub enum Cost {
    /// What it cost.
    Known(Money),
    /// Some usage had neither its own cost nor a price, or the currencies differ.
    Unknown(Unknown),
}

/// The `"unknown"` cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Unknown {
    /// `"unknown"`.
    Unknown,
}

impl Cost {
    /// `cost`, or `"unknown"` without one.
    #[must_use]
    pub fn of(cost: Option<Money>) -> Self {
        cost.map_or(Self::Unknown(Unknown::Unknown), Self::Known)
    }

    /// `self` and `cost` added: `"unknown"` once either is unknown or the currencies differ.
    ///
    /// A sum of finite amounts that overflows saturates at `f64::MAX` (or `f64::MIN`).
    #[must_use]
    pub fn plus(self, cost: Option<Money>) -> Self {
        match (self, cost) {
            (Self::Known(a), Some(b)) if a.currency == b.currency => Self::Known(Money {
                amount: saturating_add(a.amount, b.amount),
                currency: a.currency,
            }),
            _ => Self::of(None),
        }
    }
}

fn saturating_add(a: f64, b: f64) -> f64 {
    let sum = a + b;
    if sum.is_infinite() && a.is_finite() && b.is_finite() {
        f64::MAX.copysign(sum)
    } else {
        sum
    }
}

/// An API-key account's tokens and cost in one calendar month on one machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Spend {
    /// `YYYY-MM`, in the machine's local time.
    pub month: String,
    /// The tokens its lanes used.
    pub tokens: Tokens,
    /// What they cost.
    pub cost: Cost,
    /// Where `cost` comes from.
    #[serde(default)]
    pub source: SpendSource,
}

/// Where a month's cost comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SpendSource {
    /// The lanes' usage: their own cost, else their tokens by the record's `[price]`.
    #[default]
    Usage,
    /// The balance's drops between readings, when the lanes reported no tokens.
    Balance,
}

impl Spend {
    /// `self` with `tokens` costing `cost` added in `month`; another month starts again from them.
    #[must_use]
    pub fn plus(self, month: &str, tokens: Tokens, cost: Option<Money>) -> Self {
        if self.month != month {
            return Self::new(month, tokens, cost, self.source);
        }
        Self {
            tokens: self.tokens.plus(tokens),
            cost: self.cost.plus(cost),
            ..self
        }
    }

    /// `tokens` costing `cost` in `month`, by `source`.
    #[must_use]
    pub fn new(month: &str, tokens: Tokens, cost: Option<Money>, source: SpendSource) -> Self {
        Self {
            month: month.to_owned(),
            tokens,
            cost: Cost::of(cost),
            source,
        }
    }

    /// The month's spend: the balance's drops `fell` when the usage `spent` has no tokens that month, else the usage.
    #[must_use]
    pub fn of_month(spent: Option<Self>, fell: Option<Self>) -> Option<Self> {
        match (spent, fell) {
            (Some(s), Some(f)) if s.month > f.month => Some(s),
            (Some(s), Some(f)) if s.month == f.month && s.tokens != Tokens::default() => Some(s),
            (s, f) => f.or(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cost, Money};

    fn usd(amount: f64) -> Money {
        Money {
            amount,
            currency: "USD".to_owned(),
        }
    }

    #[test]
    fn cost_plus_saturates_finite_overflow() {
        assert_eq!(
            Cost::of(Some(usd(f64::MAX))).plus(Some(usd(f64::MAX))),
            Cost::of(Some(usd(f64::MAX)))
        );
        assert_eq!(
            Cost::of(Some(usd(f64::MIN))).plus(Some(usd(f64::MIN))),
            Cost::of(Some(usd(f64::MIN)))
        );
        assert_eq!(
            Cost::of(Some(usd(1.5))).plus(Some(usd(2.0))),
            Cost::of(Some(usd(3.5)))
        );
    }

    #[test]
    fn cost_plus_keeps_infinite_inputs_and_rejects_mixed_currencies() {
        assert_eq!(
            Cost::of(Some(usd(f64::INFINITY))).plus(Some(usd(1.0))),
            Cost::of(Some(usd(f64::INFINITY)))
        );
        assert_eq!(
            Cost::of(Some(usd(1.0))).plus(Some(Money {
                amount: 1.0,
                currency: "EUR".to_owned(),
            })),
            Cost::of(None)
        );
    }
}
