use shed_core::redact;
use shed_proto::{Account, Provider, RpcError};

use super::usage::{merge_usage, usage};
use crate::choice::fullest;
use crate::store::{Store, replaced};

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
    let until = resets.or(reset.filter(|t| *t > now)).unwrap_or(now + hold);
    store.limited(provider, name, &began, |r| {
        r.signed_in = true;
        r.limited_until = Some(until);
        r.limit_note = note_text(note);
        if let Some(read) = read {
            r.usage = Some(merge_usage(r.usage.take(), read));
        }
    })?;
    store.account(provider, name)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use shed_proto::flow::account::State;
    use shed_proto::{AccountAdd, UsageProbe, WindowRead};

    use super::limit;
    use crate::check::{stale, status};
    use crate::store::Store;
    use crate::store::tests::{provider, temp};

    #[tokio::test]
    async fn a_limit_holds_until_its_reset_and_a_reading_under_full_ends_it() {
        let dir = temp("check-limit");
        let store = Store::beside(&dir.path().join("state.json"));
        let mut p = provider();
        p.status = Some("echo in".into());
        p.usage = Some(UsageProbe {
            command: "cat \"$FAKE_HOME/usage\"".into(),
            env: BTreeMap::new(),
            unset: Vec::new(),
            fresh: 300,
            hold: 3600,
            windows: vec![WindowRead {
                id: "5h".into(),
                line: "Session:".into(),
                used: "% used".into(),
                resets: "resets ".into(),
            }],
            extra: None,
        });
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
        fs::write(&usage, "Session: 100% used, resets in 2h").expect("write");
        for (hold, probe) in [(7200, true), (3600, false)] {
            if !probe {
                fs::remove_file(&usage).expect("rm");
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
