use shed_core::redact;
use shed_proto::{Account, Provider, RpcError};

use super::usage::usage;
use crate::choice::fullest;
use crate::store::{Fact, Store, replaced};

const HOLD: u64 = 3600;
const NOTE: usize = 80;

fn note_text(note: Option<&str>) -> Option<String> {
    let text = note?.trim();
    let text = text
        .strip_prefix("resets ")
        .or_else(|| text.strip_prefix("Resets "))
        .unwrap_or(text)
        .trim();
    if text.is_empty() || text.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(redact(text, None).chars().take(NOTE).collect())
}

/// Holds the account with `id` at its limit, until `resets` or what its usage says; refused when that one is replaced.
pub async fn limit(
    store: &Store,
    provider: &Provider,
    (name, id): (&str, Option<&str>),
    resets: Option<u64>,
    note: Option<&str>,
) -> Result<Account, RpcError> {
    let began = store.began(provider, name)?;
    if began.id.as_deref() != id {
        return Err(replaced(provider, name));
    }
    let now = began.at;
    let past = resets.is_some_and(|t| t <= now);
    let (resets, note) = (resets.filter(|_| !past), note.filter(|_| !past));
    let read = match resets {
        Some(_) => None,
        None => usage(provider, began.folder.as_deref(), now)
            .await
            .and_then(Result::ok),
    };
    let reset = (read.as_ref()).and_then(|u| fullest(u, now)?.1);
    let hold = provider.usage.as_ref().map_or(HOLD, |u| u.hold);
    let known = resets.or(reset.filter(|t| *t > now));
    let fact = Fact::Limited {
        at: now,
        until: known.unwrap_or(now + hold),
        guess: known.is_none(),
        note: note_text(note),
        usage: read,
    };
    store.land(provider, name, &began, fact)?;
    store.account(provider, name)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_core::clock;
    use shed_proto::flow::account::State;
    use shed_proto::{AccountAdd, Provider};

    use super::limit;
    use crate::check::{stale, status};
    use crate::store::Store;
    use crate::store::tests::{add, probe, provider, temp};

    async fn overlapped(name: &str, usage: Option<&str>) -> bool {
        let dir = temp(name);
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        p.status = Some("echo in".into());
        p.usage = usage.map(|said| probe(&format!("echo '{said}'")));
        let folder = store.add(&p, &add("work", None)).expect("added").folder;
        let folder = folder.expect("a folder");
        let held = "until test -f \"$FAKE_HOME/go\"; do sleep 0.02; done; echo in";
        let slow = Provider {
            status: Some(format!(": > \"$FAKE_HOME/began\"; {held}")),
            ..p.clone()
        };
        let (began, until) = (folder.join("began"), clock::unix_now() + 7200);
        let hits = async {
            let there = move || clock::poll(clock::PATIENCE, || began.exists());
            assert!(tokio::task::spawn_blocking(there).await.expect("joined"));
            let id = store.reading(&p, "work").id;
            let hit = limit(
                &store,
                &p,
                ("work", id.as_deref()),
                Some(until),
                Some("at noon"),
            )
            .await;
            fs::write(folder.join("go"), "").expect("write");
            hit.expect("limit")
        };
        let home = "/".as_ref();
        let (read, hit) = tokio::join!(status(&store, &slow, "work", home), hits);
        for a in [hit, read.expect("status")] {
            assert_eq!(a.flow.map(|f| f.state), Some(State::AtLimit), "{name}");
            assert_eq!(a.limited_until, Some(until), "{name}");
            assert!(a.line.contains("resets at noon"), "{}", a.line);
        }
        let after = status(&store, &p, "work", home).await.expect("status");
        after.limited_until.is_some()
    }

    #[tokio::test]
    async fn bug_904_a_check_that_was_running_keeps_a_limit_that_came_meanwhile() {
        for (name, usage, holds) in [
            ("limit-no-probe", None, true),
            ("limit-full", Some("Session: 100% used, resets in 2h"), true),
            (
                "limit-under",
                Some("Session: 40% used, resets in 2h"),
                false,
            ),
        ] {
            assert_eq!(
                Box::pin(overlapped(name, usage)).await,
                holds,
                "{name}: the next check"
            );
        }
    }

    #[tokio::test]
    async fn a_slow_usage_probe_of_an_older_limit_keeps_the_newer_reset() {
        let dir = temp("limit-slow");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        let folder = store.add(&p, &add("work", None)).expect("added").folder;
        let folder = folder.expect("a folder");
        let held = "until test -f \"$FAKE_HOME/go\"; do sleep 0.02; done";
        let said = "echo 'Session: 100% used, resets in 2h'";
        p.usage = Some(probe(&format!(": > \"$FAKE_HOME/began\"; {held}; {said}")));
        let id = store.reading(&p, "work").id;
        let on = ("work", id.as_deref());
        let (began, until) = (folder.join("began"), clock::unix_now() + 86_400);
        let newer = async {
            let there = move || clock::poll(clock::PATIENCE, || began.exists());
            assert!(tokio::task::spawn_blocking(there).await.expect("joined"));
            let hit = limit(&store, &p, on, Some(until), Some("in a day")).await;
            fs::write(folder.join("go"), "").expect("write");
            hit.expect("the newer limit")
        };
        let (older, newer) = tokio::join!(limit(&store, &p, on, None, None), newer);
        for a in [newer, older.expect("the older limit")] {
            assert_eq!(a.limited_until, Some(until));
            assert!(a.line.contains("resets in a day"), "{}", a.line);
        }
        assert!(
            store.reading(&p, "work").usage.is_some(),
            "its usage counts"
        );
    }

    #[tokio::test]
    async fn a_limit_told_again_without_a_reset_keeps_the_known_end_that_is_ahead() {
        let dir = temp("limit-again");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        store.add(&p, &add("work", None)).expect("added");
        let id = store.reading(&p, "work").id;
        let on = ("work", id.as_deref());
        let until = clock::unix_now() + 7200;
        for (resets, note) in [(Some(until), "at noon"), (None, "moving the session: no")] {
            let read = limit(&store, &p, on, resets, Some(note)).await;
            let read = read.expect("limit");
            assert_eq!(read.limited_until, Some(until), "{note}");
            assert!(read.line.contains("resets at noon"), "{}", read.line);
        }
        let later = limit(&store, &p, on, Some(until + 60), Some("at one")).await;
        assert_eq!(later.expect("limit").limited_until, Some(until + 60));
    }

    #[tokio::test]
    async fn a_limit_holds_until_its_reset_and_a_reading_under_full_ends_it() {
        let dir = temp("check-limit");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        p.status = Some("echo in".into());
        p.usage = Some(probe("cat \"$FAKE_HOME/usage\""));
        let add = AccountAdd {
            provider: "fake".into(),
            name: "work".into(),
            ..AccountAdd::default()
        };
        let folder = store.add(&p, &add).expect("added").folder.expect("folder");
        let usage = folder.join("usage");
        let id = store.reading(&p, "work").id;
        let on = ("work", id.as_deref());
        fs::write(&usage, "Session: 100% used, resets in 2h").expect("write");
        let now = shed_core::clock::unix_now();
        let read = limit(&store, &p, on, None, None).await.expect("limit");
        let until = read.limited_until.expect("until");
        assert!((now + 7200..now + 7210).contains(&until), "{until}");
        assert_eq!(read.flow.as_ref().map(|f| f.state), Some(State::AtLimit));
        let read = limit(&store, &p, on, Some(now + 60), Some("1798015615"))
            .await
            .expect("limit");
        assert_eq!(read.limited_until, Some(now + 60));
        assert!(read.line.is_empty(), "{}", read.line);
        fs::write(&usage, "Session: 40% used, resets in 2h").expect("write");
        let read = status(&store, &p, "work", "/".as_ref())
            .await
            .expect("status");
        assert_eq!(
            (read.flow.as_ref().map(|f| f.state), read.limited_until),
            (Some(State::SignedIn), None)
        );
        let at = read.checked_at.expect("checked");
        assert!(!stale(&p, &read, at) && stale(&p, &read, at + 300));
        fs::remove_file(&usage).expect("rm");
        let failed = status(&store, &p, "work", "/".as_ref())
            .await
            .expect("status");
        assert_eq!(failed.usage, None);
        let read = limit(&store, &p, on, None, Some("Dec 23 at 8am (UTC+7)"))
            .await
            .expect("limit");
        let until = read.limited_until.expect("held");
        assert!((now + 3600..now + 3610).contains(&until), "{until}");
        assert_eq!(read.flow.as_ref().map(|f| f.state), Some(State::AtLimit));
        assert!(
            read.line.contains("resets Dec 23 at 8am (UTC+7)"),
            "{}",
            read.line
        );
        assert_eq!(read.usage, None);
        fs::write(&usage, "Session: 20% used, resets in 2h").expect("write");
        let cleared = status(&store, &p, "work", "/".as_ref())
            .await
            .expect("status");
        assert_eq!(
            (
                cleared.flow.as_ref().map(|f| f.state),
                cleared.limited_until
            ),
            (Some(State::SignedIn), None)
        );
        assert!(!cleared.line.contains("resets Dec 23"), "{}", cleared.line);
        fs::remove_file(&usage).expect("rm");
        for (hold, probe) in [(3600, false), (7200, true)] {
            if probe {
                fs::write(&usage, "Session: 100% used, resets in 2h").expect("write");
            }
            let past = Some("2025-01-01T00:00:00Z");
            let read = limit(&store, &p, on, Some(1_735_689_600), past).await;
            let read = read.expect("limit");
            let until = read.limited_until.expect("held");
            assert!((now + hold..now + hold + 10).contains(&until), "{until}");
            assert_eq!(read.flow.as_ref().map(|f| f.state), Some(State::AtLimit));
            assert!(!read.line.contains("2025"), "{}", read.line);
        }
    }
}
