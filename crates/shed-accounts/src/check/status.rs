use std::collections::BTreeMap;
use std::path::Path;

use shed_core::{clock, redact};
use shed_proto::flow::account::State;
use shed_proto::{Account, Provider, RpcError};

use super::balance::{Asked, balance, fell};
use super::drift::compare;
use super::usage::{merge_usage, usage, with_why};
use super::{command, month, run};
use crate::choice::fullest;
use crate::store::{Check, Reading, SLOWEST, Store, Unanswered};

const LINE: usize = 80;

fn probed(provider: &Provider, reading: &mut Reading, now: u64, tried: Unanswered, done: bool) {
    if done {
        reading.checked_at = Some(now);
    }
    if provider.status.is_none() && !done {
        reading.unanswered = Some(tried);
    }
}

pub async fn status(
    store: &Store,
    provider: &Provider,
    name: &str,
    home: &Path,
) -> Result<Account, RpcError> {
    let (folder, now) = (store.folder(provider, name)?, clock::unix_now());
    let asked = balance(store, provider, name, now).await;
    let mut reading = store.reading(provider, name);
    let check = Check {
        began: now,
        last: reading.checked_at,
    };
    let tried = Unanswered {
        at: now,
        tries: (reading.unanswered).map_or(1, |u| u.tries.saturating_add(1)),
    };
    if provider.status.is_none() {
        reading.unanswered = None;
    }
    if let Some(asked) = &asked {
        let done = !matches!(asked, Asked::Failed);
        probed(provider, &mut reading, now, tried, done);
    }
    let read = match asked {
        Some(Asked::Read(balance)) => Some(balance),
        _ => None,
    };
    let drop = fell(reading.balance.as_ref(), read.as_ref());
    reading.balance = read.or(reading.balance);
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
                unanswered: Some(tried),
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
        probed(provider, &mut reading, now, tried, read.is_some());
        reading.usage = read.map(|u| merge_usage(reading.usage.clone(), u));
    }
    store.checked(provider, name, reading, check)?;
    if let Some(drop) = drop {
        store.fell(provider, name, &month(), drop)?;
    }
    store.account(provider, name)
}

#[must_use]
pub fn stale(provider: &Provider, account: &Account, now: u64) -> bool {
    if let Some(retry_at) = account.retry_at {
        return retry_at <= now;
    }
    let due = |at: Option<u64>, wait| at.is_none_or(|t| t.saturating_add(wait) <= now);
    let state = account.flow.as_ref().map(|f| f.state);
    let probes = account.drifted() || state.is_some_and(|s| s != State::SignedOut);
    let usage = provider.usage.as_ref().map(|u| u.fresh);
    let fresh = usage
        .into_iter()
        .chain(provider.balance.as_ref().map(|b| b.fresh));
    match fresh.min().filter(|_| probes) {
        Some(fresh) => {
            let read_at = account.usage.as_ref().map(|u| u.read_at);
            due(account.checked_at.max(read_at), fresh)
        }
        None => provider.status.is_some() && due(account.checked_at, SLOWEST),
    }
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
    use crate::store::tests::{provider, temp};
    use crate::store::{SLOWEST, Store};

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
            let at = before.checked_at.expect("checked");
            assert!(!stale(&p, &before, at + SLOWEST - 1));
            assert!(stale(&p, &before, at + SLOWEST));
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
        let at = out.checked_at.expect("checked");
        assert!(!stale(&p, &out, at + SLOWEST - 1));
        assert!(stale(&p, &out, at + SLOWEST));
    }

    #[tokio::test]
    async fn bug_763_status_keeps_who_skips_usage_when_signed_out_and_keeps_limit_at_100() {
        let dir = temp("bug-763-status");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        added(&p, &store);
        p.status_read = Some(shed_proto::StatusRead {
            format: shed_proto::StatusFormat::Json,
            signed_in: "signedIn".into(),
            who: vec!["email".into()],
            how: Some("method".into()),
        });
        let probe_mark = dir.path().join("usage-ran");
        p.usage = Some(shed_proto::UsageProbe {
            command: r#"touch "$SHED_TEST_USAGE_MARK" && printf '5h window: 100%% used, resets 2099-01-01T00:00:00Z\n'"#.to_owned(),
            env: std::collections::BTreeMap::from([(
                "SHED_TEST_USAGE_MARK".to_owned(),
                probe_mark.display().to_string(),
            )]),
            unset: Vec::new(),
            fresh: 600,
            hold: 600,
            windows: vec![shed_proto::WindowRead {
                id: "5h".into(),
                line: "5h window:".into(),
                used: "% used".into(),
                resets: "resets".into(),
            }],
            extra: None,
        });
        p.status = Some(r#"printf '{"signedIn":false}'"#.into());
        let signed_out = checked(&p, &store).await;
        assert_eq!(
            signed_out.flow.as_ref().map(|f| f.state),
            Some(State::SignedOut)
        );
        assert!(!probe_mark.exists(), "usage probe ran while signed out");
        assert!(signed_out.usage.is_none());

        let future = clock::unix_now() + 3600;
        store
            .keep(
                &p,
                "work",
                crate::store::Reading {
                    limited_until: Some(future),
                    limit_note: Some("quota full".into()),
                    ..crate::store::Reading::default()
                },
            )
            .expect("limit");
        p.status = Some(r#"printf '{"signedIn":true,"email":"a@b.test","method":"oauth"}'"#.into());
        let at_full = checked(&p, &store).await;
        assert_eq!(at_full.who.as_deref(), Some("a@b.test"));
        assert!(probe_mark.exists());
        assert_eq!(at_full.limited_until, Some(future));
        assert_eq!(
            store.reading(&p, "work").limit_note.as_deref(),
            Some("quota full")
        );

        if let Some(usage) = p.usage.as_mut() {
            usage.command =
                "printf '5h window: 99%% used, resets 2099-01-01T00:00:00Z\\n'".to_owned();
        }
        let below_full = checked(&p, &store).await;
        assert_eq!(below_full.limited_until, None);
        assert_eq!(store.reading(&p, "work").limit_note, None);

        p.status = Some("sleep 600".into());
        tokio::time::pause();
        let timed_out = checked(&p, &store).await;
        tokio::time::resume();
        let retry_at = timed_out.retry_at.expect("retry_at");
        assert!(!stale(&p, &timed_out, retry_at - 1));
        assert!(stale(&p, &timed_out, retry_at));
    }
}
