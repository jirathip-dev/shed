use serde::{Deserialize, Serialize};
use shed_proto::{Provider, RpcError};

use super::{Fact, Reading, Store};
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
    pub(super) fn cleared(&self, worked: Option<u64>) -> bool {
        worked.is_some_and(|t| t > self.at)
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
            let saved_at = token.map(|t| t.saved_at);
            reading.learn(
                provider,
                Fact::Unauthed {
                    session,
                    at,
                    saved_at,
                },
            );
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
        self.learn(provider, name, id, Fact::SignedIn(at))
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

    use crate::store::tests::{add, provider, ready, temp};
    use crate::store::{Check, Fact, Reading, Store};
    use crate::token::Token;

    #[test]
    fn a_session_s_auth_failure_holds_until_a_later_sign_in() {
        let dir = temp("store-unauthed");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let reads = |name, at| {
            let id = store.reading(&p, name).id;
            store.learn(&p, name, id.as_deref(), ready(at))
        };
        for name in ["a", "b"] {
            store.add(&p, &add(name, None)).expect("added");
            reads(name, 100).expect("kept");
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
        reads("a", 150).expect("an earlier reading");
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
        reads("a", 201).expect("a later reading");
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
        let checked = |at| Reading {
            signed_in: true,
            checked_at: Some(at),
            ..Reading::default()
        };
        assert!(!mark.cleared(checked(200).worked(false)));
        assert!(mark.cleared(checked(201).worked(false)));
        assert!(!mark.cleared(Reading::default().worked(false).max(Some(200))));
        assert!(mark.cleared(Reading::default().worked(false).max(Some(201))));
        assert!(
            !mark.cleared(checked(201).worked(true)),
            "a usage probe has to show it"
        );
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
        let saw = (&store.reading(&p, "a")).into();
        store.prefer(&p, None).expect("cleared");
        let refuse = || store.reject(&p, "a", id.as_deref(), &token);
        assert!(refuse().expect("refused"));
        let check = Fact::Checked(Check {
            saw,
            ..Check::default()
        });
        let ended = store.learn(&p, "a", id.as_deref(), check);
        ended.expect("the check ends");
        assert!(!store.reading(&p, "a").preferred);
        assert!(!refuse().expect("known"), "it was forgotten");
    }
}
