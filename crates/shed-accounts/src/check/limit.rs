use shed_core::clock;
use shed_proto::{Account, Provider, RpcError};

use super::usage::usage;
use crate::choice::fullest;
use crate::store::{Reading, Store};

const HOLD: u64 = 3600;

pub async fn limit(
    store: &Store,
    provider: &Provider,
    name: &str,
    resets: Option<u64>,
) -> Result<Account, RpcError> {
    let (folder, now) = (store.folder(provider, name)?, clock::unix_now());
    let read = match resets {
        Some(_) => None,
        None => usage(provider, folder.as_deref(), now)
            .await
            .and_then(Result::ok),
    };
    let reset = (read.as_ref()).and_then(|u| fullest(u, now)?.1);
    let hold = provider.usage.as_ref().map_or(HOLD, |u| u.hold);
    let until = resets.or(reset.filter(|t| *t > now)).unwrap_or(now + hold);
    let old = store.reading(provider, name);
    let reading = Reading {
        limited_until: Some(until),
        usage: read.or(old.usage),
        ..old
    };
    store.keep(provider, name, reading)?;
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
        fs::write(&usage, "Session: 100% used, resets in 2h").expect("write");
        let now = shed_core::clock::unix_now();
        let read = limit(&store, &p, "work", None).await.expect("limit");
        let until = read.limited_until.expect("until");
        assert!((now + 7200..now + 7210).contains(&until), "{until}");
        let read = limit(&store, &p, "work", Some(now + 60))
            .await
            .expect("limit");
        assert_eq!(read.limited_until, Some(now + 60));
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
        let read = limit(&store, &p, "work", None).await.expect("limit");
        let until = read.limited_until.expect("held");
        assert!((now + 3600..now + 3610).contains(&until), "{until}");
    }
}
