#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde_json::Value;

/// An ACP session's context window use and cost, as the agent last reported it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AcpUsage {
    /// Tokens in context, once the agent has reported them.
    #[cfg_attr(feature = "schema", serde(default))]
    pub used: Option<u64>,
    /// The context window, in tokens, once the agent has reported it.
    #[cfg_attr(feature = "schema", serde(default))]
    pub size: Option<u64>,
    /// The session's total cost so far (`amount`, `currency`), when the agent reports it.
    #[cfg_attr(feature = "schema", serde(default))]
    pub cost: Option<Value>,
    /// The last turn's tokens, when the agent's prompt responses carry them.
    #[cfg_attr(feature = "schema", serde(default))]
    pub turn: Option<Tokens>,
    /// The session's tokens over its turns so far, when the agent's prompt responses carry them.
    #[cfg_attr(feature = "schema", serde(default))]
    pub total: Option<Tokens>,
}

/// Tokens a turn or a session spent, as the agent's prompt responses report them.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Tokens {
    /// Input tokens neither read from nor written to the prompt cache.
    pub input: u64,
    /// Input tokens read from the prompt cache.
    pub cache_read: u64,
    /// Input tokens written to the prompt cache.
    pub cache_write: u64,
    /// Output tokens.
    pub output: u64,
}

impl Tokens {
    /// Both counts added up.
    #[must_use]
    pub fn plus(self, o: Self) -> Self {
        Self {
            input: self.input.saturating_add(o.input),
            cache_read: self.cache_read.saturating_add(o.cache_read),
            cache_write: self.cache_write.saturating_add(o.cache_write),
            output: self.output.saturating_add(o.output),
        }
    }

    /// Cache reads as a percentage of all input tokens, or `None` with no input.
    #[must_use]
    pub fn cache_share(&self) -> Option<u64> {
        let read = u128::from(self.cache_read);
        let all = u128::from(self.input) + read + u128::from(self.cache_write);
        u64::try_from((read * 100).checked_div(all)?).ok()
    }
}

shed_record::tables!("usage");

#[cfg(test)]
mod tests {
    use super::Tokens;

    fn tokens(input: u64, cache_read: u64, cache_write: u64) -> Tokens {
        Tokens {
            input,
            cache_read,
            cache_write,
            output: 0,
        }
    }

    #[test]
    fn cache_share_is_exact_past_u64_max_over_100() {
        assert_eq!(
            tokens(0, 184_467_440_737_095_517, 0).cache_share(),
            Some(100)
        );
        assert_eq!(tokens(0, u64::MAX, 0).cache_share(), Some(100));
        assert_eq!(tokens(u64::MAX, u64::MAX, 0).cache_share(), Some(50));
        assert_eq!(tokens(u64::MAX, u64::MAX, u64::MAX).cache_share(), Some(33));
        assert_eq!(tokens(10, 90, 0).cache_share(), Some(90));
        assert_eq!(tokens(0, 0, 0).cache_share(), None);
        assert_eq!(tokens(0, 0, 5).cache_share(), Some(0));
    }
}

#[cfg(kani)]
mod laws {
    use super::Tokens;

    #[kani::proof]
    #[kani::solver(kissat)]
    fn cache_share_is_the_exact_floor_percentage() {
        let t = Tokens {
            input: kani::any(),
            cache_read: kani::any(),
            cache_write: kani::any(),
            output: kani::any(),
        };
        let read = u128::from(t.cache_read);
        let all = u128::from(t.input) + read + u128::from(t.cache_write);
        match t.cache_share() {
            None => assert_eq!(all, 0),
            Some(share) => {
                let share = u128::from(share);
                assert!(share <= 100);
                let part = share * all;
                assert!(part <= read * 100);
                assert!(read * 100 - part < all);
                if t.input == 0 && t.cache_write == 0 && t.cache_read > 0 {
                    assert_eq!(share, 100);
                }
            }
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

    fn total_input(t: Tokens) -> u64 {
        t.input
            .saturating_add(t.cache_read)
            .saturating_add(t.cache_write)
    }

    #[kani::proof]
    fn tokens_plus_is_commutative_associative_and_monotonic() {
        let (a, b, c) = (any_tokens(), any_tokens(), any_tokens());
        let zero = Tokens::default();
        assert_eq!(a.plus(zero), a);
        assert_eq!(zero.plus(a), a);
        assert_eq!(a.plus(b), b.plus(a));
        assert_eq!(a.plus(b).plus(c), a.plus(b.plus(c)));
        let ab = a.plus(b);
        assert!(ab.input >= a.input && ab.input >= b.input);
        assert!(ab.cache_read >= a.cache_read && ab.cache_read >= b.cache_read);
        assert!(ab.cache_write >= a.cache_write && ab.cache_write >= b.cache_write);
        assert!(ab.output >= a.output && ab.output >= b.output);
        let share = a.cache_share();
        let any_in = a.input > 0 || a.cache_read > 0 || a.cache_write > 0;
        assert_eq!(share.is_some(), any_in);
        if let Some(pct) = share {
            assert!(pct <= 100);
        }
        let (ta, tb, tab) = (total_input(a), total_input(b), total_input(ab));
        assert!(tab >= ta && tab >= tb);
        assert_eq!(tab == 0, ta == 0 && tb == 0);
        assert_eq!(ab.cache_share().is_some(), tab > 0);
    }
}
