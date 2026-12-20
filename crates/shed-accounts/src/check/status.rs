use std::collections::BTreeMap;
use std::path::Path;

use shed_core::{clock, redact};
use shed_proto::flow::account::State;
use shed_proto::{Account, Provider, RpcError};

use super::balance::{balance, fell};
use super::drift::compare;
use super::usage::{merge_usage, usage, with_why};
use super::{command, month, run};
use crate::choice::fullest;
use crate::store::{Reading, Store, Unanswered};

const LINE: usize = 80;

pub async fn status(
    store: &Store,
    provider: &Provider,
    name: &str,
    home: &Path,
) -> Result<Account, RpcError> {
    let (folder, now) = (store.folder(provider, name)?, clock::unix_now());
    let read = balance(store, provider, name, now).await;
    let mut reading = store.reading(provider, name);
    let drop = fell(reading.balance.as_ref(), read.as_ref());
    if provider.balance.is_some() {
        (reading.balance, reading.checked_at) = (read.or(reading.balance), Some(now));
    }
    if let Some(record) = &provider.credentials {
        reading.drift = Some(compare(record, folder.as_deref(), home).await);
    }
    let none = BTreeMap::new();
    if let Some(line) = &provider.status {
        reading = match run(&command(provider, folder.as_deref(), line, &none, &[])).await {
            Ok((ok, out, err)) => {
                let status = provider.read_status(ok, &out, &err);
                Reading {
                    signed_in: status.signed_in,
                    who: status.who.as_deref().map(|w| redact(w, None)),
                    line: redact(&status.line, None).chars().take(LINE).collect(),
                    checked_at: Some(now),
                    unanswered: None,
                    ..reading
                }
            }
            Err(why) => Reading {
                line: format!("status not read: {why}"),
                unanswered: Some(Unanswered {
                    at: now,
                    tries: reading.unanswered.map_or(1, |u| u.tries.saturating_add(1)),
                }),
                ..reading
            },
        };
    }
    if provider.usage.is_some() && reading.signed_in {
        let read = usage(provider, folder.as_deref(), now).await;
        let why = read.as_ref().and_then(|r| r.as_ref().err());
        reading.line = with_why(&reading.line, why.map(|w| redact(w, None)).as_deref());
        let read = read.and_then(Result::ok);
        if (read.as_ref())
            .and_then(|u| fullest(u, now))
            .is_some_and(|w| w.0 < 100)
        {
            reading.limited_until = None;
            reading.limit_note = None;
        }
        let read = read.map(|u| merge_usage(reading.usage.clone(), u));
        (reading.usage, reading.checked_at) = (read, Some(now));
    }
    store.keep(provider, name, reading)?;
    if let Some(drop) = drop {
        store.fell(provider, name, &month(), drop)?;
    }
    store.account(provider, name)
}

#[must_use]
pub fn stale(provider: &Provider, account: &Account, now: u64) -> bool {
    let at = (account.checked_at).max(account.usage.as_ref().map(|u| u.read_at));
    let read = |fresh| at.is_none_or(|t| t + fresh <= now);
    let signed_in = account
        .flow
        .as_ref()
        .is_some_and(|f| f.state != State::SignedOut);
    if let Some(retry_at) = account.retry_at {
        return retry_at <= now;
    }
    let usage = provider.usage.as_ref().map(|u| u.fresh);
    let fresh = usage
        .into_iter()
        .chain(provider.balance.as_ref().map(|b| b.fresh));
    signed_in && fresh.min().is_some_and(read)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_proto::AccountAdd;
    use shed_proto::flow::account::State;

    use shed_core::clock;
    use shed_proto::Provider;

    use super::{stale, status};
    use crate::check::logout;
    use crate::store::Store;
    use crate::store::tests::{provider, temp};

    #[tokio::test]
    async fn status_runs_in_the_folder_and_keeps_the_redacted_line() {
        let dir = temp("check-status");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        p.status =
            Some("test -f \"$FAKE_HOME/in\" && echo in as a@b.c sk0123456789abcdefghijkl".into());
        p.logout = Some("rm \"$FAKE_HOME/in\"".into());
        let add = AccountAdd {
            provider: "fake".into(),
            name: "work".into(),
            ..AccountAdd::default()
        };
        let folder = store.add(&p, &add).expect("added").folder.expect("folder");
        let out = status(&store, &p, "work", "/".as_ref())
            .await
            .expect("status");
        assert_eq!(out.flow.as_ref().map(|f| f.state), Some(State::SignedOut));
        fs::write(folder.join("in"), "").expect("write");
        let read = status(&store, &p, "work", "/".as_ref())
            .await
            .expect("status");
        assert_eq!(read.flow.as_ref().map(|f| f.state), Some(State::SignedIn));
        assert_eq!(read.line, "in as a@b.c [redacted]");
        assert!(read.checked_at.is_some());
        assert_eq!(store.account(&p, "work").expect("kept"), read);
        logout(&store, &p, "work").await.expect("logout");
        assert!(!folder.join("in").exists());
    }

    fn added(p: &Provider, store: &Store) {
        let add = AccountAdd {
            provider: "fake".into(),
            name: "work".into(),
            ..AccountAdd::default()
        };
        store.add(p, &add).expect("added");
    }

    async fn checked(p: &Provider, store: &Store) -> shed_proto::Account {
        status(store, p, "work", "/".as_ref())
            .await
            .expect("status")
    }

    #[tokio::test]
    async fn a_status_check_that_times_out_keeps_the_state_and_names_the_timeout() {
        let dir = temp("check-timeout");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        added(&p, &store);
        p.status = Some("echo in".into());
        let ready = checked(&p, &store).await;
        assert_eq!(ready.flow.map(|f| f.state), Some(State::SignedIn));
        p.status = Some("sleep 600".into());
        tokio::time::pause();
        let out = checked(&p, &store).await;
        tokio::time::resume();
        assert_eq!(out.flow.as_ref().map(|f| f.state), Some(State::SignedIn));
        assert!(out.line.contains("timed out"), "{}", out.line);
        assert_eq!(out.checked_at, ready.checked_at);
    }

    #[tokio::test]
    async fn an_account_whose_check_timed_out_is_stale_whatever_its_state() {
        let dir = temp("check-retry");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        added(&p, &store);
        for line in ["echo in", "exit 1"] {
            p.status = Some(line.into());
            let before = checked(&p, &store).await;
            assert!(!stale(&p, &before, clock::unix_now() + 3600));
            p.status = Some("sleep 600".into());
            tokio::time::pause();
            let out = checked(&p, &store).await;
            tokio::time::resume();
            assert_eq!(
                out.flow.as_ref().map(|f| f.state),
                before.flow.as_ref().map(|f| f.state)
            );
            assert!(stale(&p, &out, clock::unix_now() + 60));
        }
    }

    #[tokio::test]
    async fn a_status_command_that_says_signed_out_marks_the_account_signed_out() {
        let dir = temp("check-out");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        added(&p, &store);
        p.status = Some("echo in".into());
        let ready = checked(&p, &store).await;
        assert_eq!(ready.flow.map(|f| f.state), Some(State::SignedIn));
        p.status = Some("echo not signed in; exit 1".into());
        let out = checked(&p, &store).await;
        assert_eq!(out.flow.as_ref().map(|f| f.state), Some(State::SignedOut));
        assert!(!stale(&p, &out, clock::unix_now() + 3600));
    }
}
