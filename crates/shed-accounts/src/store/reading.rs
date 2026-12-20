use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use shed_proto::{Balance, Drift, ErrorCode, Provider, RpcError, Spend, Usage};

use super::{Ends, Store, Unanswered, Unauthed, Used, io, write_private};
use crate::token;

static KEEPING: Mutex<()> = Mutex::new(());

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

/// What shed last read of one account.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reading {
    /// Signed in or out.
    #[serde(default, deserialize_with = "read_signed_in", alias = "state")]
    pub signed_in: bool,
    /// Who it is signed in as.
    pub who: Option<String>,
    /// The status line, redacted.
    pub line: String,
    /// When the status command ran.
    pub checked_at: Option<u64>,
    /// The last usage reading.
    pub usage: Option<Usage>,
    /// The last balance reading.
    #[serde(default)]
    pub balance: Option<Balance>,
    /// When its last limit ends.
    #[serde(default)]
    pub limited_until: Option<u64>,
    /// The provider's reset text while a limit is held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_note: Option<String>,
    /// The `saved_at` of the token the proxy's upstream refused.
    #[serde(default)]
    pub rejected: Option<u64>,
    /// What the last drift check found.
    #[serde(default)]
    pub drift: Option<Drift>,
    /// `auto` picks it first while it is ready.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preferred: bool,
    /// Its tokens and cost this month; only `spent` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend: Option<Spend>,
    /// Its balance's drops this month; only `fell` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fell: Option<Spend>,
    /// Its tokens and cost by day (`YYYY-MM-DD`), then ACP agent id; only `spent` and `age` write it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub daily: BTreeMap<String, BTreeMap<String, Used>>,
    /// A session's auth failure; only `unauthed` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unauthed: Option<Unauthed>,
    /// Its end date; only `set_ends`, `signed_in` and `ending` write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Ends>,
    /// Its last status checks that did not complete; only `status` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unanswered: Option<Unanswered>,
}

impl Store {
    fn readings_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub(super) fn readings(&self) -> BTreeMap<String, Reading> {
        let text = fs::read_to_string(self.readings_file()).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub(super) fn update(
        &self,
        f: impl FnOnce(&mut BTreeMap<String, Reading>),
    ) -> Result<(), RpcError> {
        let _held = KEEPING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.readings();
        f(&mut all);
        let file = self.readings_file();
        let json = serde_json::to_vec(&all).map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        Self::made(&self.root)?;
        write_private(&file, &json).map_err(io(&file))
    }

    pub fn keep(&self, provider: &Provider, name: &str, reading: Reading) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let was = all.get(&key);
            let spend = was.and_then(|r| r.spend.clone());
            let fell = was.and_then(|r| r.fell.clone());
            let daily = was.map(|r| r.daily.clone()).unwrap_or_default();
            let unauthed = was.and_then(|r| r.unauthed.clone());
            let ends = was.and_then(|r| r.ends.clone());
            all.insert(
                key,
                Reading {
                    spend,
                    fell,
                    daily,
                    unauthed,
                    ends,
                    ..reading
                },
            );
        })
    }

    pub fn reject(&self, provider: &Provider, name: &str) -> Result<bool, RpcError> {
        let Some(saved_at) =
            token::info(&self.token_file(provider, name), None).map(|t| t.saved_at)
        else {
            return Ok(false);
        };
        let key = format!("{}/{name}", provider.agent);
        let mut fresh = false;
        self.update(|all| {
            let reading = all.entry(key).or_default();
            fresh = reading.rejected != Some(saved_at);
            reading.rejected = Some(saved_at);
        })?;
        Ok(fresh)
    }

    pub fn prefer(&self, provider: &Provider, name: Option<&str>) -> Result<(), RpcError> {
        let ours = format!("{}/", provider.agent);
        self.update(|all| {
            for (key, reading) in all.iter_mut() {
                reading.preferred &= !key.starts_with(&ours);
            }
            if let Some(name) = name {
                all.entry(format!("{ours}{name}")).or_default().preferred = true;
            }
        })
    }

    /// What shed last read of the account.
    #[must_use]
    pub fn reading(&self, provider: &Provider, name: &str) -> Reading {
        let key = format!("{}/{name}", provider.agent);
        self.readings().remove(&key).unwrap_or_default()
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
        let ready: super::Reading = serde_json::from_str(
            r#"{"state":"ready","who":null,"line":"","checked_at":1,"usage":null}"#,
        )
        .expect("ready");
        let out: super::Reading = serde_json::from_str(
            r#"{"state":"signed-out","who":null,"line":"","checked_at":1,"usage":null}"#,
        )
        .expect("signed-out");
        assert!(ready.signed_in);
        assert!(!out.signed_in);
    }
}
