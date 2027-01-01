#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use shed_proto_acp::Tokens;

/// What a million tokens of each kind cost, for agents whose usage carries no cost.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "schema", derive(JsonSchema), serde(deny_unknown_fields))]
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq)]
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(JsonSchema),
    serde(rename_all = "lowercase")
)]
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Spend {
    /// `YYYY-MM`, in the machine's local time.
    pub month: String,
    /// The tokens its lanes used.
    pub tokens: Tokens,
    /// What they cost.
    pub cost: Cost,
    /// Where `cost` comes from.
    #[cfg_attr(feature = "schema", serde(default))]
    pub source: SpendSource,
}

/// Where a month's cost comes from.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(JsonSchema),
    serde(rename_all = "lowercase")
)]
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

shed_record::tables!("money");

#[cfg(kani)]
mod laws {
    use super::*;

    fn currency(usd: bool) -> String {
        if usd { "USD" } else { "EUR" }.to_owned()
    }

    fn month(idx: u8) -> String {
        match idx % 4 {
            0 => "2026-10",
            1 => "2026-11",
            2 => "2026-12",
            _ => "2027-01",
        }
        .to_owned()
    }

    fn any_money() -> Money {
        Money {
            amount: kani::any_where(|x: &f64| x.is_finite()),
            currency: currency(kani::any()),
        }
    }

    fn any_tokens() -> Tokens {
        Tokens {
            input: kani::any(),
            cache_read: kani::any(),
            cache_write: kani::any(),
            output: kani::any(),
        }
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn cost_and_spend_preserve_currency_and_month_order() {
        let a: Option<Money> = kani::any::<bool>().then(any_money);
        let b: Option<Money> = kani::any::<bool>().then(any_money);
        let sum = Cost::of(a.clone()).plus(b.clone());
        match (&a, &b) {
            (Some(ma), Some(mb)) if ma.currency == mb.currency => match &sum {
                Cost::Known(m) => {
                    let (x, y, z) = (ma.amount, mb.amount, m.amount);
                    assert_eq!(m.currency, ma.currency);
                    let raw = x + y;
                    let capped = if raw.is_finite() {
                        raw
                    } else {
                        f64::MAX.copysign(raw)
                    };
                    assert!(z.is_finite());
                    assert_eq!(z.to_bits(), capped.to_bits());
                    if x >= 0.0 && y >= 0.0 {
                        assert!(z >= x && z >= y);
                    }
                }
                Cost::Unknown(_) => panic!("matching currencies stay known"),
            },
            _ => assert!(matches!(sum, Cost::Unknown(_))),
        }
        let m1 = month(kani::any());
        let m2 = month(kani::any());
        let (t1, t2) = (any_tokens(), any_tokens());
        let src = if kani::any() {
            SpendSource::Usage
        } else {
            SpendSource::Balance
        };
        let s1 = Spend::new(&m1, t1, a.clone(), src);
        let s2 = s1.clone().plus(&m2, t2, b.clone());
        assert_eq!(s2.month, m2);
        assert_eq!(s2.source, src);
        if m1 == m2 {
            assert_eq!(s2.tokens, t1.plus(t2));
            assert_eq!(s2.cost, sum);
        } else {
            assert_eq!(s2.tokens, t2);
            assert_eq!(s2.cost, Cost::of(b.clone()));
        }
        let fell = Spend::new(&m2, Tokens::default(), b, SpendSource::Balance);
        let chosen = Spend::of_month(Some(s1.clone()), Some(fell.clone()));
        if m1 > m2 || (m1 == m2 && t1 != Tokens::default()) {
            assert_eq!(chosen, Some(s1));
        } else {
            assert_eq!(chosen, Some(fell));
        }
        assert_eq!(Spend::of_month(None, None), None);
        let usd = |amount| {
            Some(Money {
                amount,
                currency: currency(true),
            })
        };
        let near = Cost::of(usd(1.0)).plus(usd(f64::MAX));
        assert_eq!(near, Cost::of(usd(f64::MAX)));
        let over = Cost::of(usd(f64::MAX)).plus(usd(f64::MAX));
        assert_eq!(over, Cost::of(usd(f64::MAX)));
        let under = Cost::of(usd(f64::MIN)).plus(usd(f64::MIN));
        assert_eq!(under, Cost::of(usd(f64::MIN)));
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
