use std::collections::BTreeMap;
use std::path::Path;

use shed_core::redact;
use shed_proto::flow::account::State;
use shed_proto::{Account, Provider, RpcError};

use super::balance::balance;
use super::drift::compare;
use super::usage::usage;
use super::{command, run};
use crate::store::{Check, Fact, SLOWEST, Said, Store};

const LINE: usize = 80;

async fn said(provider: &Provider, folder: Option<&Path>, line: &str) -> Result<Said, String> {
    let ran = run(&command(provider, folder, line, &BTreeMap::new(), &[])).await;
    let (ok, out, err) = ran.map_err(|why| format!("status not read: {why}"))?;
    let status = provider.read_status(ok, &out, &err);
    Ok(Said {
        signed_in: status.signed_in,
        who: status.who.as_deref().map(|w| redact(w, None)),
        line: redact(&status.line, None).chars().take(LINE).collect(),
    })
}

pub async fn status(
    store: &Store,
    provider: &Provider,
    name: &str,
    home: &Path,
) -> Result<Account, RpcError> {
    let began = store.began(provider, name)?;
    let folder = began.folder.as_deref();
    let balance = balance(provider, &began).await;
    let drift = match &provider.credentials {
        Some(record) => Some(compare(record, folder, home).await),
        None => None,
    };
    let status = match &provider.status {
        Some(line) => Some(said(provider, folder, line).await),
        None => None,
    };
    let signed_in = match &status {
        Some(Ok(said)) => said.signed_in,
        _ => store.reading(provider, name).signed_in,
    };
    let read = if signed_in {
        usage(provider, folder, began.at).await
    } else {
        None
    };
    let check = Check {
        began: began.at,
        saw: began.saw,
        balance,
        drift,
        status,
        usage: read.map(|r| r.map_err(|why| redact(&why, None))),
    };
    store.land(provider, name, &began, Fact::Checked(check))?;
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
    use crate::check::{drift, limit, logout};
    use crate::store::tests::{add, provider, remove, temp};
    use crate::store::{Fact, SLOWEST, Store};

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
        logout(&p, Some(&folder)).await;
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
        let id = store.reading(&p, "work").id;
        let limited = Fact::Limited {
            at: future - 3600,
            until: future,
            guess: false,
            note: Some("quota full".into()),
            usage: None,
        };
        let hit = store.learn(&p, "work", id.as_deref(), limited);
        hit.expect("limit");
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

    #[derive(Debug, Clone, Copy)]
    enum Slow {
        Status,
        Limit,
        Drift,
    }

    async fn slow(what: Slow, store: &Store, p: &Provider) -> Result<(), shed_proto::RpcError> {
        let home = "/".as_ref();
        match what {
            Slow::Status => status(store, p, "work", home).await.map(drop),
            Slow::Limit => {
                let id = store.reading(p, "work").id;
                let on = ("work", id.as_deref());
                limit(store, p, on, None, None).await.map(drop)
            }
            Slow::Drift => drift(store, p, "work", home).await.map(drop),
        }
    }

    fn held(what: Slow, dir: &std::path::Path) -> Provider {
        let (began, go) = (dir.join("began"), dir.join("go"));
        let wait = format!(
            "touch '{}'; until test -e '{}'; do sleep 0.01; done; echo in",
            began.display(),
            go.display()
        );
        let mut p = provider();
        match what {
            Slow::Status => p.status = Some(wait),
            Slow::Limit => {
                p.usage = Some(shed_proto::UsageProbe {
                    command: wait,
                    env: std::collections::BTreeMap::new(),
                    unset: Vec::new(),
                    fresh: 600,
                    hold: 600,
                    windows: Vec::new(),
                    extra: None,
                });
            }
            Slow::Drift => {
                p.credentials = Some(shed_proto::CredentialsRecord {
                    file: "login".into(),
                    default_dir: ".fake".into(),
                    service: "Fake".into(),
                    folder_hash: 8,
                    keychain: ["sh", "-c", &wait].map(str::to_owned).to_vec(),
                    missing: 44,
                });
            }
        }
        p
    }

    async fn has_begun(dir: &std::path::Path) {
        let began = dir.join("began");
        let there = move || clock::poll(clock::PATIENCE, || began.exists());
        let began = tokio::task::spawn_blocking(there).await;
        assert!(began.expect("polled"), "it never began");
    }

    #[tokio::test]
    async fn what_a_slow_check_learned_of_a_removed_account_reaches_no_later_one() {
        for (what, again) in [
            (Slow::Status, true),
            (Slow::Limit, true),
            (Slow::Drift, true),
            (Slow::Status, false),
            (Slow::Limit, false),
            (Slow::Drift, false),
        ] {
            let dir = temp("check-outlived");
            let store = Store::beside(&dir.path().join("state.json"));
            let go = dir.path().join("go");
            let p = held(what, dir.path());
            let [old, new] = ["old", "new"].map(|n| dir.path().join(n));
            for folder in [&old, &new] {
                fs::create_dir(folder).expect("mkdir");
                fs::write(folder.join("login"), "a login").expect("login");
            }
            let adopt = |folder| store.add(&p, &add("work", Some(folder))).expect("adopted");
            adopt(&old);
            let swap = async {
                has_begun(dir.path()).await;
                remove(&store, &p, "work").expect("removed");
                if again {
                    adopt(&new);
                }
                fs::write(&go, "").expect("go");
            };
            let (ended, ()) = tokio::join!(slow(what, &store, &p), swap);
            assert!(ended.is_ok() || !again, "{what:?}: {ended:?}");
            let read = store.reading(&p, "work");
            assert!(!read.signed_in, "{what:?}, added again: {again}");
            assert_eq!(
                (read.checked_at, read.limited_until, read.drift),
                (None, None, None),
                "{what:?}, added again: {again}"
            );
            assert!(read.line.is_empty(), "{what:?}: {}", read.line);
        }
    }

    #[tokio::test]
    async fn a_limit_or_a_drift_found_late_undoes_no_newer_check() {
        for (what, newer) in [
            (Slow::Limit, Slow::Status),
            (Slow::Drift, Slow::Status),
            (Slow::Drift, Slow::Drift),
            (Slow::Status, Slow::Drift),
            (Slow::Status, Slow::Limit),
        ] {
            let case = format!("{what:?} after {newer:?}");
            let dir = temp("check-overtaken");
            let store = Store::beside(&dir.path().join("state.json"));
            let copies = |says: &str| shed_proto::CredentialsRecord {
                file: "login".into(),
                default_dir: ".fake".into(),
                service: "Fake".into(),
                folder_hash: 8,
                keychain: ["echo", says].map(str::to_owned).to_vec(),
                missing: 44,
            };
            let mut old = held(what, dir.path());
            old.credentials = old.credentials.or_else(|| Some(copies("another")));
            let new = Provider {
                status: Some("echo not signed in; exit 1".into()),
                credentials: Some(copies("a login")),
                ..provider()
            };
            let folder = store.add(&new, &add("work", None)).expect("added").folder;
            fs::write(folder.expect("folder").join("login"), "a login").expect("login");
            let overtakes = async {
                has_begun(dir.path()).await;
                slow(newer, &store, &new).await.expect("the newer one");
                let read = store.reading(&new, "work");
                fs::write(dir.path().join("go"), "").expect("go");
                read
            };
            let (late, read) = tokio::join!(slow(what, &store, &old), overtakes);
            late.expect("the older one");
            let now = store.reading(&new, "work");
            assert_eq!(now.drift, read.drift, "{case}");
            let untold = matches!((what, newer), (Slow::Limit, Slow::Status));
            let limited = now.limited_until.is_some();
            assert_eq!(limited, read.limited_until.is_some() || untold, "{case}");
            let counts = matches!((what, newer), (Slow::Status, Slow::Drift));
            assert_eq!(now.signed_in, read.signed_in || counts, "{case}");
        }
    }
}
