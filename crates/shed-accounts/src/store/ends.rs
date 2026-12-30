use serde::{Deserialize, Serialize};
use shed_proto::{AccountEnd, EndPhase, Provider, RpcError, TokenInfo, day_start};

use super::{DAY, Store, bad};

/// The owner's end date for an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ends {
    /// `YYYY-MM-DD`, in UTC.
    pub on: String,
    /// The owner was warned it is ending.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warned: bool,
}

impl Ends {
    pub(super) fn shown(&self, token: Option<&TokenInfo>, now: u64) -> Option<AccountEnd> {
        let day = day_start(&self.on)?;
        let fresh_token = token.is_some_and(|t| t.saved_at.saturating_add(DAY) >= day);
        (!fresh_token).then(|| AccountEnd {
            on: self.on.clone(),
            phase: EndPhase::of(day, now),
        })
    }
}

impl Store {
    /// Sets the account's end date (`YYYY-MM-DD`, UTC), or clears it.
    pub fn set_ends(
        &self,
        provider: &Provider,
        name: &str,
        on: Option<&str>,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        if on.is_some_and(|d| day_start(d).is_none()) {
            return Err(bad("an end date is YYYY-MM-DD"));
        }
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let reading = all.entry(key).or_default();
            let same = |e: &&Ends| Some(e.on.as_str()) == on;
            let warned = reading.ends.as_ref().filter(same).is_some_and(|e| e.warned);
            reading.ends = on.map(|on| Ends {
                on: on.to_owned(),
                warned,
            });
        })
    }

    /// The warning for an account whose end date's last day has begun at `now`, once per date.
    pub fn ending(
        &self,
        provider: &Provider,
        name: &str,
        now: u64,
    ) -> Result<Option<String>, RpcError> {
        if (self.reading(provider, name).ends).is_none_or(|e| e.warned) {
            return Ok(None);
        }
        let account = self.account_at(provider, name, now)?;
        let Some(end) = account.ends.filter(|e| e.phase != EndPhase::Ends) else {
            return Ok(None);
        };
        let key = format!("{}/{name}", provider.agent);
        let mut fresh = false;
        self.update(|all| {
            let held = all.get_mut(&key).and_then(|r| r.ends.as_mut());
            if let Some(ends) = held.filter(|e| e.on == end.on && !e.warned) {
                (ends.warned, fresh) = (true, true);
            }
        })?;
        let why = format!(
            "account {}/{name} ends {}: auto no longer picks it; sign in again or set a later date",
            provider.agent, end.on
        );
        Ok(fresh.then_some(why))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_proto::EndPhase;

    use crate::store::tests::{add, provider, temp};
    use crate::store::{DAY, Reading, Store};

    #[test]
    fn auto_skips_an_account_from_the_day_before_its_end_and_warns_once() {
        let dir = temp("store-ends");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let ready = |name| Reading {
            signed_in: true,
            checked_at: Some(100),
            ..store.reading(&p, name)
        };
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
            store.keep(&p, name, ready(name)).expect("kept");
        }
        store.prefer(&p, Some("a")).expect("preferred");
        let end = shed_proto::day_start("2027-01-01").expect("a date");
        let (before, inside) = (end - DAY - 1, end - DAY);
        let pick = |now| crate::choice::pick(&store.ls_at(&p, now), None, now).expect("picked");
        let phase = |now| {
            store
                .account_at(&p, "a", now)
                .expect("a")
                .ends
                .map(|e| e.phase)
        };
        assert!(store.set_ends(&p, "a", Some("2027-1-1")).is_err());
        store.set_ends(&p, "a", Some("2027-01-01")).expect("set");
        store.keep(&p, "a", ready("a")).expect("a reading keeps it");
        assert_eq!(phase(before), Some(EndPhase::Ends));
        assert_eq!(pick(before), "a");
        assert_eq!(store.ending(&p, "a", before).expect("read"), None);
        assert_eq!(phase(inside), Some(EndPhase::Ending));
        assert_eq!(phase(end), Some(EndPhase::Ended));
        assert_eq!(pick(inside), "b");
        let warned = store.ending(&p, "a", inside).expect("read");
        assert!(warned.is_some_and(|w| w.starts_with("account fake/a ends 2027-01-01")));
        assert_eq!(store.ending(&p, "a", inside + 60).expect("read"), None);
        store
            .set_ends(&p, "a", Some("2027-01-01"))
            .expect("the same date");
        assert_eq!(store.ending(&p, "a", inside + 120).expect("read"), None);
        let id = store.reading(&p, "a").id;
        let signs_in = |id: Option<&str>, at| store.signed_in(&p, "a", id, at);
        signs_in(id.as_deref(), before).expect("an earlier sign-in");
        assert_eq!(phase(inside), Some(EndPhase::Ending));
        signs_in(None, inside + 180).expect("another account's sign-in");
        assert_eq!(phase(inside), Some(EndPhase::Ending));
        signs_in(id.as_deref(), inside + 180).expect("a sign-in");
        assert_eq!(phase(inside), None);
        assert_eq!(pick(inside), "a");
        store
            .set_ends(&p, "a", Some("2027-01-01"))
            .expect("set again");
        assert_eq!(pick(inside), "b");
        store
            .set_ends(&p, "a", Some("2027-02-01"))
            .expect("a later date");
        assert_eq!(pick(inside), "a");
        let later = shed_proto::day_start("2027-02-01").expect("a date") - DAY;
        assert!(store.ending(&p, "a", later).expect("read").is_some());
        let token = store.token_file(&p, "a");
        fs::write(&token, "t").expect("token");
        let file = fs::File::options().write(true).open(&token).expect("open");
        let saved = std::time::UNIX_EPOCH + std::time::Duration::from_secs(later + 1);
        file.set_modified(saved).expect("mtime");
        assert_eq!(phase(later + 2), None, "a new token");
        store.set_ends(&p, "b", None).expect("cleared");
        assert_eq!(store.account_at(&p, "b", inside).expect("b").ends, None);
    }
}
