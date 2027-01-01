use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use shed_proto::{Balance, Drift, ErrorCode, Provider, RpcError, Spend, Usage};

use super::{Ends, Fact, LastLimit, Store, Unanswered, Unauthed, Used, io, key_of, write_private};

static KEEPING: Mutex<u64> = Mutex::new(0);

pub(super) type Held = MutexGuard<'static, u64>;

pub(super) fn hold() -> Held {
    KEEPING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read_signed_in<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Bool(bool),
        State(String),
    }
    match Value::deserialize(d)? {
        Value::Bool(v) => Ok(v),
        Value::State(s) => Ok(s == "ready"),
    }
}

/// What shed last read of one account; it changes only by a [`Fact`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reading {
    /// Which account of the name it is of; only `add` makes one, and an account from before ids has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Signed in or out.
    #[serde(default, deserialize_with = "read_signed_in", alias = "state")]
    pub signed_in: bool,
    /// Who it is signed in as.
    pub who: Option<String>,
    /// The status line, redacted.
    pub line: String,
    /// When a check last completed.
    pub checked_at: Option<u64>,
    /// The last usage reading.
    pub usage: Option<Usage>,
    /// The last balance reading of the key it holds; only [`Fact::Checked`] writes it, and [`Fact::Keyed`] drops it.
    #[serde(default)]
    pub balance: Option<Balance>,
    /// When its last limit ends.
    #[serde(default)]
    pub limited_until: Option<u64>,
    /// How many limits were recorded, so a check can tell one that came while it ran.
    #[serde(default)]
    pub limits: u64,
    /// The provider's reset text while a limit is held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_note: Option<String>,
    /// The `saved_at` of the token the proxy's upstream refused; only [`Fact::Refused`] writes it, and [`Fact::Keyed`] drops it.
    #[serde(default)]
    pub rejected: Option<u64>,
    /// What the last drift check found; only a check writes it.
    #[serde(default)]
    pub drift: Option<Drift>,
    /// The turn of the check that found it.
    #[serde(default)]
    pub drift_turn: u64,
    /// `auto` picks it first while it is ready; only [`Fact::Preferred`] writes it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preferred: bool,
    /// Its tokens and cost this month; only [`Fact::Spent`] writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend: Option<Spend>,
    /// Its balance's drops this month; only [`Fact::Checked`] writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fell: Option<Spend>,
    /// Its tokens and cost by day (`YYYY-MM-DD`), then ACP agent id; only [`Fact::Spent`] and [`Fact::Aged`] write it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub daily: BTreeMap<String, BTreeMap<String, Used>>,
    /// A session's auth failure; only [`Fact::Unauthed`] writes it, and a check counts its try; it goes once the login is seen to work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unauthed: Option<Unauthed>,
    /// Its end date; only [`Fact::Ends`], [`Fact::SignedIn`] and [`Fact::Warned`] write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Ends>,
    /// Its last checks that did not complete; only [`Fact::Checked`] writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unanswered: Option<Unanswered>,
    /// The turn of the last check that completed or found a limit; checks take theirs in the order they begin.
    #[serde(default)]
    pub turn: u64,
    /// The turn of the last check that read it under its limit; only a limit found after that one began still holds.
    #[serde(default)]
    pub under_turn: u64,
    /// What its last limits leave to an older one that lands after them.
    #[serde(default)]
    pub last_limit: LastLimit,
}

impl Store {
    fn readings_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub(super) fn readings(&self) -> BTreeMap<String, Reading> {
        self.saved().unwrap_or_default()
    }

    pub(super) fn saved(&self) -> Result<BTreeMap<String, Reading>, RpcError> {
        let file = self.readings_file();
        let text = match fs::read_to_string(&file) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
            read => read.map_err(io(&file))?,
        };
        serde_json::from_str(&text).map_err(|e| io(&file)(e.into()))
    }

    pub(super) fn update(
        &self,
        f: impl FnOnce(&mut BTreeMap<String, Reading>),
    ) -> Result<(), RpcError> {
        self.write(&hold(), f)
    }

    pub(super) fn write(
        &self,
        _held: &Held,
        f: impl FnOnce(&mut BTreeMap<String, Reading>),
    ) -> Result<(), RpcError> {
        let mut all = self.saved()?;
        f(&mut all);
        let file = self.readings_file();
        let json = serde_json::to_vec(&all)
            .and_then(|json| {
                serde_json::from_slice::<BTreeMap<String, Reading>>(&json).map(|_| json)
            })
            .map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        Self::made(&self.root)?;
        write_private(&file, &json).map_err(io(&file))
    }

    pub fn prefer(&self, provider: &Provider, name: Option<&str>) -> Result<(), RpcError> {
        let ours = format!("{}/", provider.agent);
        let chosen = name.map(|name| key_of(provider, name));
        self.update(|all| {
            if let Some(chosen) = &chosen {
                all.entry(chosen.clone()).or_default();
            }
            for (key, reading) in all.iter_mut().filter(|(key, _)| key.starts_with(&ours)) {
                let fact = Fact::Preferred(chosen.as_ref() == Some(key));
                reading.learn(provider, fact);
            }
        })
    }

    /// What shed last read of the account.
    #[must_use]
    pub fn reading(&self, provider: &Provider, name: &str) -> Reading {
        self.known(provider, name).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use crate::store::Store;
    use crate::store::tests::{add, provider, temp};

    #[test]
    fn one_account_is_preferred_and_none_clears_it() {
        let dir = temp("store-prefer");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
        }
        let preferred = |store: &Store| -> Vec<_> {
            let held = store.ls(&p).into_iter().filter(|a| a.preferred);
            held.map(|a| a.name).collect()
        };
        store.prefer(&p, Some("a")).expect("a");
        store.prefer(&p, Some("b")).expect("b");
        assert_eq!(preferred(&store), ["b"]);
        store.prefer(&p, None).expect("cleared");
        assert!(preferred(&store).is_empty());
    }

    #[test]
    fn legacy_accounts_json_state_strings_deserialize_into_signed_in() {
        for (state, signed_in) in [("ready", true), ("signed-out", false)] {
            let old = serde_json::json!({"state": state, "line": "", "checked_at": 1});
            let read: super::Reading = serde_json::from_value(old).expect(state);
            assert_eq!(read.signed_in, signed_in, "{state}");
        }
    }
}
