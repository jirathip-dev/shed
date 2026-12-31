use serde::{Deserialize, Serialize};
use shed_proto::{EndPhase, Provider, RpcError, TokenInfo, day_start};

use super::{Reading, Store};
use crate::token;

/// The longest wait between two checks of an account, in seconds.
pub const SLOWEST: u64 = 1800;

/// A live session on the account said its login is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unauthed {
    /// The session that said it.
    pub session: String,
    /// When, in unix seconds.
    pub at: u64,
    /// Checks since that did not show the login works.
    #[serde(default)]
    pub tries: u32,
    /// When the last of them began, in unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried_at: Option<u64>,
}

/// Status checks in a row that did not complete: timed out or did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unanswered {
    /// When the last one was tried, in unix seconds.
    pub at: u64,
    /// How many in a row.
    pub tries: u32,
}

impl Unanswered {
    /// When the next check is due: a minute after the first, doubling up to half an hour.
    #[must_use]
    pub fn retry_at(self) -> u64 {
        let wait = 60_u64 << self.tries.saturating_sub(1).min(5);
        self.at.saturating_add(wait.min(SLOWEST))
    }
}

impl Unauthed {
    pub(super) fn cleared(
        &self,
        provider: &Provider,
        reading: &Reading,
        token: Option<&TokenInfo>,
    ) -> bool {
        let worked = match provider.usage {
            Some(_) => reading.usage.as_ref().map(|u| u.read_at),
            None => reading.checked_at.filter(|_| reading.signed_in),
        };
        let paid = reading.balance.as_ref().filter(|_| !reading.signed_in);
        let key = paid.map(|b| b.read_at).max(token.map(|t| t.saved_at));
        worked.max(key).is_some_and(|t| t > self.at)
    }

    pub(super) fn retry_at(&self, provider: &Provider, reading: &Reading) -> Option<u64> {
        let said_out = provider.status.is_some()
            && !reading.signed_in
            && reading.checked_at.is_some_and(|t| t > self.at);
        let last = Unanswered {
            at: self.tried_at.unwrap_or(self.at),
            tries: self.tries.saturating_add(1),
        };
        (!said_out).then(|| last.retry_at())
    }

    pub(super) fn tried(self, began: u64) -> Self {
        if began < self.at {
            return self;
        }
        Self {
            tries: self.tries.saturating_add(1),
            tried_at: Some(began),
            ..self
        }
    }
}

impl Store {
    /// Marks the account with `id` signed out: `session` said its login is gone at `at`; a mark that still holds keeps its back-off.
    pub fn unauthed(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        session: &str,
        at: u64,
    ) -> Result<(), RpcError> {
        self.folder(provider, name)?;
        let session = session.to_owned();
        self.update_of(provider, name, id, |reading| {
            let token = token::info(&self.token_file(provider, name), None);
            let was = reading.unauthed.take();
            let held = was.filter(|u| !u.cleared(provider, reading, token.as_ref()));
            reading.unauthed = Some(Unauthed {
                session,
                at,
                tries: held.as_ref().map_or(0, |u| u.tries),
                tried_at: held.map(|u| u.tried_at.unwrap_or(u.at)),
            });
        })
    }

    /// A sign-in at `at` to the account with `id`: it clears an end date whose last day has begun.
    pub fn signed_in(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        at: u64,
    ) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            if !self.is_still(all, provider, name, id) {
                return;
            }
            let Some(reading) = all.get_mut(&key) else {
                return;
            };
            let day = reading.ends.as_ref().and_then(|e| day_start(&e.on));
            if day.is_some_and(|d| EndPhase::of(d, at) != EndPhase::Ends) {
                reading.ends = None;
            }
        })
    }
}

#[cfg(kani)]
mod laws {
    use super::{SLOWEST, Unanswered};

    #[kani::proof]
    fn the_next_check_is_due_in_one_to_thirty_minutes() {
        let (at, tries): (u64, u32) = (kani::any(), kani::any());
        let due = Unanswered { at, tries }.retry_at();
        assert!(due >= at.saturating_add(60));
        assert!(due <= at.saturating_add(SLOWEST));
        let more = kani::any_where(|n: &u32| *n >= tries);
        assert!(Unanswered { at, tries: more }.retry_at() >= due);
        let later = kani::any_where(|t: &u64| *t >= at);
        assert!(Unanswered { at: later, tries }.retry_at() >= due);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_proto::flow::account::State;

    use crate::store::tests::{add, provider, temp};
    use crate::store::{Reading, Store};
    use crate::token::Token;

    #[test]
    fn a_session_s_auth_failure_holds_until_a_later_sign_in() {
        let dir = temp("store-unauthed");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let ready = |name, checked_at| Reading {
            signed_in: true,
            checked_at: Some(checked_at),
            line: "in".into(),
            ..store.reading(&p, name)
        };
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
            store.keep(&p, name, ready(name, 100)).expect("kept");
        }
        store.prefer(&p, Some("a")).expect("preferred");
        let pick = || crate::choice::pick(&store.ls(&p), None, 0).expect("picked");
        assert_eq!(pick(), "a");
        let id = store.reading(&p, "a").id;
        store
            .unauthed(&p, "a", id.as_deref(), "l", 200)
            .expect("marked");
        let a = || store.account(&p, "a").expect("read");
        let state = |acct: shed_proto::Account| acct.flow.map(|f| f.state);
        assert_eq!(state(a()), Some(State::SignedOut));
        assert_eq!(a().line, "auth required (session l, at 200)");
        assert_eq!(pick(), "b");
        assert_eq!(
            state(store.account(&p, "b").expect("b")),
            Some(State::SignedIn)
        );
        store
            .keep(&p, "a", ready("a", 150))
            .expect("an earlier reading");
        assert_eq!(state(a()), Some(State::SignedOut));
        let token = store.token_file(&p, "a");
        let saved = |at| {
            fs::write(&token, "t").expect("token");
            let file = fs::File::options().write(true).open(&token).expect("open");
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
            file.set_modified(at).expect("mtime");
        };
        saved(190);
        assert_eq!(state(a()), Some(State::SignedOut), "a token already there");
        saved(250);
        assert_eq!(state(a()), Some(State::SignedIn), "a new token");
        fs::remove_file(&token).expect("rm");
        assert_eq!(state(a()), Some(State::SignedOut));
        store
            .keep(&p, "a", ready("a", 201))
            .expect("a later reading");
        assert_eq!(
            (state(a()), a().line),
            (Some(State::SignedIn), "in".to_owned())
        );
        assert_eq!(pick(), "a");
    }

    #[test]
    fn bug_763_unanswered_retry_at_doubles_and_caps_at_half_hour() {
        let base = 1_700_000_000_u64;
        let expected = [
            (0, 60),
            (1, 60),
            (2, 120),
            (3, 240),
            (4, 480),
            (5, 960),
            (6, 1800),
            (7, 1800),
            (u32::MAX, 1800),
        ];
        for (tries, wait) in expected {
            let u = super::Unanswered { at: base, tries };
            assert_eq!(u.retry_at(), base + wait, "tries={tries}");
        }
        let sat = super::Unanswered {
            at: u64::MAX - 10,
            tries: 1,
        };
        assert_eq!(sat.retry_at(), u64::MAX);
    }

    #[test]
    fn bug_763_unauthed_cleared_requires_strictly_later_timestamp() {
        let mark = super::Unauthed {
            session: "s".into(),
            at: 200,
            tries: 0,
            tried_at: None,
        };
        let at_same = Reading {
            signed_in: true,
            checked_at: Some(200),
            ..Reading::default()
        };
        let at_after = Reading {
            signed_in: true,
            checked_at: Some(201),
            ..Reading::default()
        };
        let tok_same = shed_proto::TokenInfo {
            saved_at: 200,
            expires_at: None,
            rejected: false,
        };
        let tok_after = shed_proto::TokenInfo {
            saved_at: 201,
            expires_at: None,
            rejected: false,
        };
        let p = provider();
        assert!(!mark.cleared(&p, &at_same, None));
        assert!(mark.cleared(&p, &at_after, None));
        assert!(!mark.cleared(&p, &Reading::default(), Some(&tok_same)));
        assert!(mark.cleared(&p, &Reading::default(), Some(&tok_after)));
    }

    #[test]
    fn a_check_that_began_before_a_preference_or_a_refusal_undoes_neither() {
        let dir = temp("store-late-check");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("a", None)).expect("added");
        let token = Token::from_raw("t".into());
        let id = store.reading(&p, "a").id;
        let saved = store.save_token(&p, "a", id.as_deref(), &token);
        saved.expect("token");
        store.prefer(&p, Some("a")).expect("a");
        let began = store.reading(&p, "a");
        store.prefer(&p, None).expect("cleared");
        let refuse = || store.reject(&p, "a", id.as_deref(), &token);
        assert!(refuse().expect("refused"));
        store.keep(&p, "a", began).expect("the check ends");
        assert!(!store.reading(&p, "a").preferred);
        assert!(!refuse().expect("known"), "it was forgotten");
    }
}
