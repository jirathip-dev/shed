use std::collections::BTreeMap;
use std::mem;
use std::path::PathBuf;

use shed_core::clock;
use shed_proto::{Drift, Provider, RpcError, Usage};

use super::reading::hold;
use super::{Reading, Store, Unauthed, replaced};
use crate::check::merge_quota;
use crate::token::{self, Token};

pub(crate) struct Began {
    pub(crate) folder: Option<PathBuf>,
    pub(crate) id: Option<String>,
    pub(crate) key: Option<Token>,
    pub(crate) at: u64,
    turn: u64,
}

impl Began {
    fn overtaken(&self, turn: u64) -> bool {
        turn > self.turn
    }
}

fn later(last: u64, saved: u64) -> u64 {
    saved.max(last).saturating_add(1)
}

fn unauthed(provider: &Provider, was: &Reading, now: &Reading) -> Option<Unauthed> {
    let mark = was.unauthed.clone();
    mark.filter(|u| [was, now].iter().all(|r| !u.cleared(provider, r, None)))
}

impl Reading {
    pub(crate) fn drifted(&mut self, drift: Drift, began: &Began) {
        if !began.overtaken(self.drift_turn) {
            (self.drift, self.drift_turn) = (Some(drift), began.turn);
        }
    }
}

impl Store {
    pub(crate) fn began(&self, provider: &Provider, name: &str) -> Result<Began, RpcError> {
        let mut last = hold();
        let folder = self.folder(provider, name)?;
        let reading = self.known(provider, name)?;
        let saved = reading.turn.max(reading.drift_turn);
        *last = later(*last, saved);
        let file = self.token_file(provider, name);
        let asked = token::info(&file, None)
            .filter(|t| provider.balance.is_some() && reading.rejected != Some(t.saved_at));
        Ok(Began {
            folder,
            id: reading.id,
            key: asked.and_then(|_| Token::read(&file).ok()),
            at: clock::unix_now(),
            turn: *last,
        })
    }

    /// The account's folder and its id, read together.
    pub fn whose(
        &self,
        provider: &Provider,
        name: &str,
    ) -> Result<(Option<PathBuf>, Option<String>), RpcError> {
        let began = self.began(provider, name)?;
        Ok((began.folder, began.id))
    }

    pub(super) fn known(&self, provider: &Provider, name: &str) -> Result<Reading, RpcError> {
        let key = format!("{}/{name}", provider.agent);
        Ok(self.saved()?.remove(&key).unwrap_or_default())
    }

    pub(crate) fn while_still<T>(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        f: impl FnOnce() -> T,
    ) -> Result<T, RpcError> {
        let _held = hold();
        if self.is_still(&self.saved()?, provider, name, id) {
            Ok(f())
        } else {
            Err(replaced(provider, name))
        }
    }

    pub(super) fn update_of(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        f: impl FnOnce(&mut Reading),
    ) -> Result<(), RpcError> {
        self.update(|all| {
            if self.is_still(all, provider, name, id) {
                f(all.entry(format!("{}/{name}", provider.agent)).or_default());
            }
        })
    }

    pub(super) fn is_still(
        &self,
        all: &BTreeMap<String, Reading>,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
    ) -> bool {
        let now = all.get(&format!("{}/{name}", provider.agent));
        now.and_then(|r| r.id.as_deref()) == id && self.folder(provider, name).is_ok()
    }

    /// Keeps `reading`, changed from one [`Store::reading`] gave: dropped when its account is gone or its `id` is not the account's.
    pub fn keep(&self, provider: &Provider, name: &str, reading: Reading) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            if !self.is_still(all, provider, name, reading.id.as_deref()) {
                return;
            }
            let was = all.entry(key).or_default();
            *was = Reading {
                unauthed: unauthed(provider, was, &reading),
                rejected: was.rejected,
                balance: was.balance.take(),
                preferred: was.preferred,
                spend: was.spend.take(),
                fell: was.fell.take(),
                daily: mem::take(&mut was.daily),
                ends: was.ends.take(),
                drift: was.drift,
                drift_turn: was.drift_turn,
                turn: was.turn,
                ..reading
            };
        })
    }

    /// Merges the plan usage a session of the account with `id` reported into what is known now; a report older than that is dropped.
    pub fn quota(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        usage: Usage,
    ) -> Result<(), RpcError> {
        self.update_of(provider, name, id, |now| {
            if (now.usage.as_ref()).is_some_and(|u| u.read_at > usage.read_at) {
                return;
            }
            let was = now.clone();
            now.usage = Some(merge_quota(now.usage.take(), usage));
            now.unauthed = unauthed(provider, &was, now);
        })
    }

    pub(crate) fn learned(
        &self,
        provider: &Provider,
        name: &str,
        began: &Began,
        learn: impl FnOnce(&mut Reading),
    ) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let other = |k: &Token| !self.holds(provider, name, k);
            if !self.is_still(all, provider, name, began.id.as_deref())
                || began.key.as_ref().is_some_and(other)
            {
                return;
            }
            let was = all.entry(key).or_default();
            if !began.overtaken(was.turn) {
                learn(was);
            }
        })
    }

    pub(crate) fn checked(
        &self,
        provider: &Provider,
        name: &str,
        began: &Began,
        learn: impl FnOnce(&mut Reading),
    ) -> Result<(), RpcError> {
        self.learned(provider, name, began, |was| {
            let mut now = Reading {
                checked_at: None,
                ..was.clone()
            };
            learn(&mut now);
            if now.checked_at.is_some() {
                now.turn = began.turn;
            } else {
                now.checked_at = was.checked_at;
            }
            now.unauthed = unauthed(provider, was, &now).map(|u| u.tried(began.at));
            *was = now;
        })
    }

    pub(crate) fn limited(
        &self,
        provider: &Provider,
        name: &str,
        began: &Began,
        learn: impl FnOnce(&mut Reading),
    ) -> Result<(), RpcError> {
        self.learned(provider, name, began, |was| {
            let mut now = was.clone();
            learn(&mut now);
            now.turn = began.turn;
            now.unauthed = unauthed(provider, was, &now);
            *was = now;
        })
    }
}

#[cfg(kani)]
mod laws {
    use super::{Began, later};

    fn began(turn: u64) -> Began {
        Began {
            folder: None,
            id: None,
            key: None,
            at: kani::any(),
            turn,
        }
    }

    #[kani::proof]
    fn a_check_loses_only_to_one_that_began_after_it() {
        let (last, saved, since): (u64, u64, u64) = (kani::any(), kani::any(), kani::any());
        kani::assume(last < u64::MAX - 1 && saved < u64::MAX - 1 && since < u64::MAX);
        let first = began(later(last, saved));
        assert!(!first.overtaken(saved) && !first.overtaken(first.turn));
        let second = began(later(first.turn, since));
        assert!(first.overtaken(second.turn));
        assert!(!second.overtaken(first.turn));
        let done: u64 = kani::any();
        assert_eq!(first.overtaken(done), done > first.turn);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use shed_core::clock;
    use shed_proto::{Balance, Provider, Usage};

    use super::{Began, hold};
    use crate::oauth::{Login, Logins, ResolvedAuth, resolve};
    use crate::store::reading::Held;
    use crate::store::tests::{Temp, add, provider, remove, temp};
    use crate::store::{Reading, Store};
    use crate::token::Token;

    fn world(tag: &str) -> (Temp, Store, Provider) {
        let dir = temp(tag);
        let store = Store::beside(&dir.path().join("state.json"));
        (dir, store, provider())
    }

    fn begin(store: &Store, p: &Provider) -> Began {
        store.began(p, "a").expect("began")
    }

    fn ends(store: &Store, p: &Provider, began: &Began) {
        let learn = |r: &mut Reading| {
            r.signed_in = true;
            r.who = Some("old".into());
            r.line = "in as old".into();
            r.checked_at = Some(began.at);
        };
        store.checked(p, "a", began, learn).expect("checked");
    }

    fn pays(store: &Store, p: &Provider, began: &Began, total: f64) {
        let balance = Balance {
            currency: "CNY".into(),
            total,
            read_at: began.at,
        };
        let learn = |r: &mut Reading| {
            r.balanced(balance, &crate::check::month());
            r.checked_at = Some(began.at);
        };
        store.checked(p, "a", began, learn).expect("checked");
    }

    fn paid(store: &Store, p: &Provider) -> (Option<f64>, Option<serde_json::Value>) {
        let a = store.account(p, "a").expect("a");
        let spend = serde_json::to_value(&a.spend).expect("json");
        let cost = spend.pointer("/cost/amount").cloned();
        (a.balance.map(|b| b.total), cost)
    }

    fn untouched(store: &Store, p: &Provider) {
        let read = store.reading(p, "a");
        assert!(!read.signed_in, "the old login signed it in");
        assert_eq!((read.who, read.checked_at), (None, None));
        assert!(read.line.is_empty(), "{}", read.line);
    }

    #[test]
    fn a_check_that_outlives_its_account_leaves_the_next_one_of_that_name_signed_out() {
        let (_dir, store, p) = world("keep-outlived");
        store.add(&p, &add("a", None)).expect("added");
        let began = begin(&store, &p);
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        ends(&store, &p, &began);
        untouched(&store, &p);
        ends(&store, &p, &begin(&store, &p));
        assert!(store.reading(&p, "a").signed_in, "its own check counts");
        store.add(&p, &add("a", None)).expect("the same account");
        assert!(store.reading(&p, "a").signed_in, "a second add forgot it");
    }

    #[test]
    fn a_check_that_ends_after_its_account_is_removed_writes_no_reading() {
        let (dir, store, p) = world("keep-gone");
        store.add(&p, &add("a", None)).expect("added");
        let (began, reading) = (begin(&store, &p), store.reading(&p, "a"));
        remove(&store, &p, "a").expect("removed");
        ends(&store, &p, &began);
        store.keep(&p, "a", reading).expect("kept");
        let kept = std::fs::read_to_string(dir.path().join("accounts/accounts.json"));
        assert_eq!(kept.expect("readings"), "{}");
    }

    #[test]
    fn an_account_from_before_ids_keeps_its_checks_and_leaves_the_next_one_none() {
        let (dir, store, p) = world("keep-legacy");
        store.add(&p, &add("a", None)).expect("added");
        let file = dir.path().join("accounts/accounts.json");
        std::fs::write(&file, "{}").expect("an older shed's file");
        let began = begin(&store, &p);
        ends(&store, &p, &began);
        let reading = store.reading(&p, "a");
        assert!(reading.signed_in);
        store.keep(&p, "a", reading.clone()).expect("kept");
        assert!(store.reading(&p, "a").signed_in, "its own reading counts");
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        ends(&store, &p, &began);
        untouched(&store, &p);
        store.keep(&p, "a", reading).expect("kept");
        untouched(&store, &p);
        assert!(store.reading(&p, "a").id.is_some(), "it lost its id");
    }

    #[test]
    fn a_balance_drop_counts_only_with_the_reading_it_came_with() {
        let (_dir, store, p) = world("keep-fell");
        store.add(&p, &add("a", None)).expect("added");
        pays(&store, &p, &begin(&store, &p), 5.0);
        let began = begin(&store, &p);
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        pays(&store, &p, &began, 3.0);
        assert_eq!(paid(&store, &p), (None, None), "the account before it paid");
        pays(&store, &p, &begin(&store, &p), 3.0);
        pays(&store, &p, &begin(&store, &p), 1.0);
        assert_eq!(paid(&store, &p), (Some(1.0), Some(2.0.into())));
    }

    #[test]
    fn a_check_that_began_before_the_last_one_that_completed_changes_nothing() {
        let (_dir, store, p) = world("keep-turn");
        store.add(&p, &add("a", None)).expect("added");
        pays(&store, &p, &begin(&store, &p), 5.0);
        let (older, newer) = (begin(&store, &p), begin(&store, &p));
        pays(&store, &p, &newer, 3.0);
        let once = (Some(3.0), Some(2.0.into()));
        assert_eq!(paid(&store, &p), once);
        pays(&store, &p, &older, 4.0);
        assert_eq!(paid(&store, &p), once, "it brought its balance back");
        pays(&store, &p, &begin(&store, &p), 3.0);
        assert_eq!(paid(&store, &p), once, "a drop counted twice");
    }

    #[test]
    fn a_check_that_learned_nothing_keeps_what_an_older_one_learned_meanwhile() {
        let (_dir, store, p) = world("keep-nothing");
        store.add(&p, &add("a", None)).expect("added");
        pays(&store, &p, &begin(&store, &p), 5.0);
        let (older, newer) = (begin(&store, &p), begin(&store, &p));
        let failed = |began| store.checked(&p, "a", began, |r| r.line = "not read".into());
        failed(&newer).expect("a failed check");
        pays(&store, &p, &older, 3.0);
        failed(&newer).expect("a failed check");
        let once = (Some(3.0), Some(2.0.into()));
        assert_eq!(paid(&store, &p), once);
        assert_eq!(store.reading(&p, "a").checked_at, Some(older.at));
    }

    #[test]
    fn a_check_after_a_restart_takes_a_turn_after_the_last_one_saved() {
        let (_dir, store, p) = world("keep-restart");
        store.add(&p, &add("a", None)).expect("added");
        let long_ago = store.update(|all| {
            for r in all.values_mut() {
                r.turn = 1 << 40;
            }
        });
        long_ago.expect("written");
        ends(&store, &p, &begin(&store, &p));
        assert!(store.reading(&p, "a").signed_in, "its turn had gone");
    }

    #[test]
    fn readings_that_cannot_be_read_are_never_written_over() {
        let (dir, store, p) = world("keep-unread");
        let token = Token::from_raw("t".into());
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        store
            .save_token(&p, "a", id.as_deref(), &token)
            .expect("saved");
        let file = dir.path().join("accounts/accounts.json");
        for broken in [&b"{\"fake/a\":{"[..], b"\xff\xfe", b""] {
            std::fs::write(&file, broken).expect("write");
            let refused = [
                store.add(&p, &add("b", None)).map(drop),
                store.save_token(&p, "a", id.as_deref(), &token),
                store.prefer(&p, Some("a")),
                store.began(&p, "a").map(drop),
                remove(&store, &p, "a").map(drop),
            ];
            for why in refused {
                let why = why.expect_err("written over");
                assert!(why.message.contains("accounts.json"), "{why}");
            }
            assert_eq!(std::fs::read(&file).expect("read"), broken);
            assert!(store.account(&p, "b").is_err(), "a half-made account");
            assert!(store.holds(&p, "a", &token), "it lost its token");
        }
    }

    fn waits<T: Send>(held: Held, op: impl FnOnce() -> T + Send, then: impl FnOnce(&Held)) -> T {
        std::thread::scope(|s| {
            let op = s.spawn(op);
            let early = clock::poll(Duration::from_millis(60), || op.is_finished());
            then(&held);
            drop(held);
            assert!(!early, "it did not wait for the change under way");
            op.join().expect("it ended")
        })
    }

    #[test]
    fn a_check_begins_on_the_folder_and_the_id_of_one_account() {
        let (dir, store, p) = world("keep-began");
        let [one, two] = ["one", "two"].map(|n| dir.path().join(n));
        for folder in [&one, &two] {
            std::fs::create_dir(folder).expect("mkdir");
        }
        store.add(&p, &add("a", Some(&one))).expect("added");
        let held = hold();
        let entry = store.entry(&p, "a");
        std::fs::remove_file(&entry).expect("unlinked");
        std::os::unix::fs::symlink(&two, &entry).expect("linked");
        let began = waits(
            held,
            || store.began(&p, "a"),
            |held| {
                let next = Reading {
                    id: Some("two".into()),
                    ..Reading::default()
                };
                let replaced = store.write(held, |all| {
                    all.insert("fake/a".into(), next);
                });
                replaced.expect("replaced");
            },
        );
        let Began { folder, id, .. } = began.expect("began");
        assert_eq!((folder, id.as_deref()), (Some(two), Some("two")));
    }

    fn signs(store: &Store, provider: &Provider) -> Result<ResolvedAuth, (u16, String)> {
        let login = Login {
            store,
            provider,
            name: "a",
            home: "/".as_ref(),
        };
        let on = tokio::runtime::Builder::new_current_thread().build();
        let logins = Logins::default();
        on.expect("a runtime")
            .block_on(resolve(&login, &logins, None))
    }

    #[test]
    fn the_proxy_signs_with_the_id_and_the_token_of_one_account() {
        let (_dir, store, p) = world("keep-signs");
        let [old, new] = ["old", "new"].map(|t| Token::from_raw(t.into()));
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let save = store.save_token(&p, "a", id.as_deref(), &old);
        save.expect("saved");
        assert!(store.reject(&p, "a", id.as_deref(), &old).expect("refused"));
        let signs = || signs(&store, &p).map(|a| (a.id, a.token.same(&new)));
        let signed = waits(hold(), signs, |held| {
            let next = Reading {
                id: Some("two".into()),
                ..Reading::default()
            };
            let replaced = store.write(held, |all| {
                all.insert("fake/a".into(), next);
            });
            replaced.expect("replaced");
            new.save(&store.token_file(&p, "a")).expect("its token");
        });
        assert_eq!(signed, Ok((Some("two".into()), true)));
    }

    #[test]
    fn an_account_is_added_removed_and_given_a_token_one_change_at_a_time() {
        let (_dir, store, p) = world("keep-turns");
        let token = Token::from_raw("t".into());
        waits(hold(), || store.add(&p, &add("a", None)), |_| ()).expect("added");
        let id = store.reading(&p, "a").id;
        let save = || store.save_token(&p, "a", id.as_deref(), &token);
        waits(hold(), save, |_| ()).expect("saved");
        waits(hold(), || remove(&store, &p, "a"), |_| ()).expect("removed");
    }

    #[test]
    fn an_added_account_starts_without_a_reading_left_under_its_name() {
        let (dir, store, p) = world("keep-left");
        let root = dir.path().join("accounts");
        std::fs::create_dir_all(&root).expect("mkdir");
        let left =
            r#"{"fake/a":{"signed_in":true,"who":"old","line":"in","checked_at":1,"usage":null}}"#;
        std::fs::write(root.join("accounts.json"), left).expect("an older shed's leftover");
        store.add(&p, &add("a", None)).expect("added");
        untouched(&store, &p);
    }

    fn used(at: u64, pct: u8) -> Usage {
        window("5h", at, pct)
    }

    fn window(id: &str, at: u64, pct: u8) -> Usage {
        let window = serde_json::json!({"id": id, "used_pct": pct});
        let usage = serde_json::json!({"windows": [window], "read_at": at});
        serde_json::from_value(usage).expect("usage")
    }

    #[test]
    fn a_quota_changes_the_usage_alone_and_only_with_a_later_one() {
        let (_dir, store, p) = world("keep-quota");
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let quota = |at, pct| store.quota(&p, "a", id.as_deref(), used(at, pct));
        quota(100, 10).expect("the first");
        let limit = |r: &mut Reading| {
            (r.signed_in, r.limited_until) = (true, Some(900));
            (r.limit_note, r.checked_at) = (Some("at 9".into()), Some(150));
        };
        (store.limited(&p, "a", &begin(&store, &p), limit)).expect("limited");
        let mut want = serde_json::to_value(store.reading(&p, "a")).expect("json");
        for (at, pct, now) in [(200, 20, (200, 20)), (120, 12, (200, 20))] {
            quota(at, pct).expect("a report");
            want["usage"] = serde_json::to_value(used(now.0, now.1)).expect("json");
            let read = serde_json::to_value(store.reading(&p, "a")).expect("json");
            assert_eq!(read, want, "at {at}");
        }
    }

    #[test]
    fn a_quota_older_than_the_reading_brings_back_no_window_and_no_extra() {
        let (_dir, store, p) = world("keep-quota-late");
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let quota = |usage| store.quota(&p, "a", id.as_deref(), usage).expect("quota");
        quota(used(200, 20));
        let late = Usage {
            extra: Some(true),
            ..window("7d", 100, 100)
        };
        quota(late);
        assert_eq!(store.reading(&p, "a").usage, Some(used(200, 20)));
        quota(window("7d", 200, 30));
        let both = store.reading(&p, "a").usage.expect("usage");
        let read: Vec<_> = both.windows.iter().map(|w| (&*w.id, w.used_pct)).collect();
        assert_eq!(read, [("5h", 20), ("7d", 30)], "one of the same second");
    }

    #[test]
    fn what_a_session_says_of_its_account_reaches_no_later_one_of_that_name() {
        let (_dir, store, p) = world("keep-session");
        store.add(&p, &add("a", None)).expect("added");
        let first = store.reading(&p, "a").id;
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        let next = store.reading(&p, "a").id;
        let read = || serde_json::to_value(store.reading(&p, "a")).expect("json");
        let says = |id: Option<&str>| {
            store.quota(&p, "a", id, used(100, 10)).expect("quota");
            store.unauthed(&p, "a", id, "s", 100).expect("unauthed");
            let (day, tokens) = (("x", "2026-12-01"), shed_proto::Tokens::default());
            store.spent(&p, "a", id, day, tokens, None).expect("spent");
        };
        let blank = read();
        for stale in [first.as_deref(), None] {
            says(stale);
            assert_eq!(read(), blank, "{stale:?} is another account's");
        }
        says(next.as_deref());
        for field in ["usage", "unauthed", "daily"] {
            assert!(!read()[field].is_null(), "its own {field}");
        }
    }

    #[test]
    fn no_change_leaves_readings_that_cannot_be_read_back() {
        let (_dir, store, p) = world("keep-finite");
        store.add(&p, &add("a", None)).expect("added");
        pays(&store, &p, &begin(&store, &p), f64::MAX);
        pays(&store, &p, &begin(&store, &p), f64::NAN);
        assert_eq!(paid(&store, &p), (Some(f64::MAX), None));
        pays(&store, &p, &begin(&store, &p), f64::MIN);
        assert_eq!(paid(&store, &p), (Some(f64::MIN), None), "no finite drop");
        let id = store.reading(&p, "a").id;
        let endless = shed_proto::Money {
            amount: f64::INFINITY,
            currency: "USD".into(),
        };
        let (day, none) = (("x", "2026-12-01"), shed_proto::Tokens::default());
        let spent = store.spent(&p, "a", id.as_deref(), day, none, Some(endless));
        spent.expect_err("it would not read back");
        store.add(&p, &add("b", None)).expect("still readable");
        assert_eq!(store.reading(&p, "a").id, id);
    }

    #[test]
    fn a_refused_key_stays_unused_while_the_readings_cannot_be_read() {
        let (dir, store, folder) = world("keep-refused");
        let key = Provider {
            config_dir_var: None,
            ..provider()
        };
        let token = Token::from_raw("t".into());
        store.add(&folder, &add("a", None)).expect("added");
        let id = store.reading(&folder, "a").id;
        let saved = store.save_token(&folder, "a", id.as_deref(), &token);
        saved.expect("saved");
        let refused = store.reject(&folder, "a", id.as_deref(), &token);
        assert!(refused.expect("refused"));
        let file = dir.path().join("accounts/accounts.json");
        std::fs::write(file, "{").expect("write");
        for p in [folder, key] {
            let p = Provider {
                token_var: Some("FAKE_TOKEN".into()),
                ..p
            };
            let none = std::collections::BTreeMap::new();
            let run = crate::env::Injected::for_run(&store, &p, "a", &none, "/".as_ref());
            let why = run.map(drop).expect_err("a run got it");
            assert!(why.message.contains("accounts.json"), "{why}");
            let why = signs(&store, &p).map(drop).expect_err("the proxy got it");
            assert!(why.1.contains("accounts.json"), "{}", why.1);
        }
    }
}
