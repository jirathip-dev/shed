use serde::{Deserialize, Serialize};
use shed_proto::{Cost, RpcError, Tokens, UsageDay, UsageParams, day_start};

use super::{DAY, Reading, Store};

/// Tokens and what they cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Used {
    /// The tokens.
    pub tokens: Tokens,
    /// What they cost.
    pub cost: Cost,
}

impl Store {
    /// The rows of `p`'s days that pass its filters, by day, provider, account and agent.
    #[must_use]
    pub fn days(&self, p: &UsageParams) -> Vec<UsageDay> {
        let mut rows = Vec::new();
        for (key, reading) in self.readings() {
            let Some((provider, account)) = key.split_once('/') else {
                continue;
            };
            for (day, agents) in reading.daily {
                for (agent, used) in agents {
                    let row = UsageDay {
                        day: day.clone(),
                        provider: provider.to_owned(),
                        account: account.to_owned(),
                        agent,
                        tokens: used.tokens,
                        cost: used.cost,
                    };
                    if p.keeps(&row) {
                        rows.push(row);
                    }
                }
            }
        }
        rows.sort_by(|a, b| {
            (&a.day, &a.provider, &a.account, &a.agent).cmp(&(
                &b.day,
                &b.provider,
                &b.account,
                &b.agent,
            ))
        });
        rows
    }

    /// Drops the days more than `keep_days` before `today` (`YYYY-MM-DD`); writes nothing when none is.
    pub fn age(&self, today: &str, keep_days: u64) -> Result<(), RpcError> {
        let Some(cut) = day_start(today).map(|t| t.saturating_sub(keep_days.saturating_mul(DAY)))
        else {
            return Ok(());
        };
        let old = |day: &String| day_start(day).is_none_or(|t| t < cut);
        let any = |r: &Reading| r.daily.keys().any(old);
        if !self.readings().values().any(any) {
            return Ok(());
        }
        self.update(|all| {
            for reading in all.values_mut() {
                reading.daily.retain(|day, _| !old(day));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_proto::{Cost, Money, Tokens, UsageParams};

    use crate::store::Store;
    use crate::store::tests::{add, provider, temp};

    #[test]
    fn readings_on_two_days_and_two_agents_roll_up_per_day_and_agent_and_age_out() {
        let dir = temp("store-daily");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
        }
        let usd = |amount| {
            Some(Money {
                amount,
                currency: "USD".into(),
            })
        };
        let t = |input, output| Tokens {
            input,
            output,
            ..Tokens::default()
        };
        for (name, agent, day, tokens, cost) in [
            ("a", "x-acp", "2026-12-01", t(100, 10), usd(0.5)),
            ("a", "x-acp", "2026-12-01", t(50, 5), usd(0.25)),
            ("a", "y-acp", "2026-12-01", t(7, 1), None),
            ("a", "x-acp", "2026-12-02", t(1, 1), usd(0.125)),
            ("b", "y-acp", "2026-12-02", t(3, 3), usd(1.0)),
        ] {
            let id = store.reading(&p, name).id;
            store
                .spent(&p, name, id.as_deref(), (agent, day), tokens, cost)
                .expect("spent");
        }
        store.keep(&p, "a", store.reading(&p, "a")).expect("kept");
        let rows = |from: &str, to: &str, account: Option<&str>, agent: Option<&str>| {
            let params = UsageParams {
                from: from.into(),
                to: to.into(),
                account: account.map(Into::into),
                agent: agent.map(Into::into),
            };
            (store.days(&params).into_iter())
                .map(|r| (r.day, r.provider, r.account, r.agent, r.tokens, r.cost))
                .collect::<Vec<_>>()
        };
        let row = |day: &str, account: &str, agent: &str, tokens, cost| {
            let (day, provider) = (day.to_owned(), "fake".to_owned());
            (
                day,
                provider,
                account.into(),
                agent.into(),
                tokens,
                Cost::of(cost),
            )
        };
        let all = vec![
            row("2026-12-01", "a", "x-acp", t(150, 15), usd(0.75)),
            row("2026-12-01", "a", "y-acp", t(7, 1), None),
            row("2026-12-02", "a", "x-acp", t(1, 1), usd(0.125)),
            row("2026-12-02", "b", "y-acp", t(3, 3), usd(1.0)),
        ];
        assert_eq!(rows("2026-11-01", "2026-12-31", None, None), all);
        assert_eq!(rows("2026-12-02", "2026-12-02", None, None), all[2..]);
        assert_eq!(rows("2026-12-01", "2026-12-02", Some("b"), None), all[3..]);
        let y = rows("2026-12-01", "2026-12-02", None, Some("y-acp"));
        assert_eq!(y, [all[1].clone(), all[3].clone()]);
        assert_eq!(store.account(&p, "a").expect("a").spend, None);
        store.age("2026-12-31", 29).expect("aged");
        assert_eq!(rows("2026-11-01", "2026-12-31", None, None), all[2..]);
        let file = dir.path().join("accounts/accounts.json");
        let written = fs::metadata(&file)
            .and_then(|m| m.modified())
            .expect("mtime");
        store.age("2026-12-31", 29).expect("aged again");
        let again = fs::metadata(&file)
            .and_then(|m| m.modified())
            .expect("mtime");
        assert_eq!(written, again);
    }

    #[test]
    fn bug_806_age_retains_cutoff_day_drops_older_and_invalid_and_surfaces_write_error() {
        let dir = temp("bug-806-age");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("a", None)).expect("added");
        let tok = Tokens {
            input: 10,
            output: 2,
            ..Tokens::default()
        };
        let id = store.reading(&p, "a").id;
        for day in ["2026-12-01", "2026-12-02", "not-a-day"] {
            store
                .spent(&p, "a", id.as_deref(), ("x-acp", day), tok, None)
                .expect("spent");
        }
        store.age("", 29).expect("invalid today is a no-op");
        let all = UsageParams {
            from: "2000-01-01".into(),
            to: "2099-12-31".into(),
            account: None,
            agent: None,
        };
        assert_eq!(store.days(&all).len(), 2);
        store.age("2026-12-31", 29).expect("aged");
        let left: Vec<String> = store.days(&all).into_iter().map(|r| r.day).collect();
        assert_eq!(left, ["2026-12-02"]);
        let raw = fs::read_to_string(dir.path().join("accounts/accounts.json")).expect("read");
        assert!(!raw.contains("not-a-day"));

        fs::create_dir_all(dir.path().join("accounts/accounts.new")).expect("blocker dir");
        let err = store
            .age("2027-01-31", 1)
            .expect_err("write failure must surface");
        assert!(err.message.contains("accounts.json"), "{err}");
    }
}
