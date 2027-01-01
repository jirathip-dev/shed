use std::collections::BTreeMap;
use std::path::PathBuf;

use shed_core::clock;
use shed_proto::{Provider, RpcError, Usage};

use super::marks::Answer;
use super::reading::hold;
use super::step::step;
use super::{Asked, Check, Fact, Reading, Saw, Store, replaced};
use crate::token::{self, Token};

pub(crate) struct Began {
    pub(crate) folder: Option<PathBuf>,
    pub(crate) id: Option<String>,
    pub(crate) key: Option<Token>,
    pub(crate) at: u64,
    pub(crate) saw: Saw,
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

impl Reading {
    pub(super) fn learn(&mut self, provider: &Provider, fact: Fact) {
        *self = step(provider.usage.is_some(), std::mem::take(self), fact);
    }

    fn land(&mut self, provider: &Provider, began: &Began, mut fact: Fact) -> bool {
        let turn = began.turn;
        match &mut fact {
            Fact::Checked(_) if began.overtaken(self.turn) => return false,
            Fact::Checked(check) => {
                check.drift = check.drift.filter(|_| !began.overtaken(self.drift_turn));
                if check.completed() {
                    self.turn = turn;
                }
                if check.drift.is_some() {
                    self.drift_turn = turn;
                }
                if check.under() == Answer::Said(true) {
                    self.under_turn = turn;
                }
            }
            Fact::Limited { .. } if began.overtaken(self.under_turn) => return false,
            Fact::Limited { at, .. } => {
                if let Some(checked_at) = self.checked_at.filter(|_| began.overtaken(self.turn)) {
                    *at = checked_at.saturating_sub(1).min(*at);
                }
                self.turn = self.turn.max(turn);
            }
            Fact::Drift(_) if began.overtaken(self.drift_turn) => return false,
            Fact::Drift(_) => self.drift_turn = turn,
            _ => {}
        }
        self.order_limit(turn, &mut fact);
        self.learn(provider, fact);
        true
    }
}

impl Store {
    pub(crate) fn began(&self, provider: &Provider, name: &str) -> Result<Began, RpcError> {
        let mut last = hold();
        let folder = self.folder(provider, name)?;
        let reading = self.known(provider, name)?;
        let saved = (reading.turn.max(reading.drift_turn)).max(reading.under_turn);
        *last = later(*last, saved);
        let file = self.token_file(provider, name);
        let asked = token::info(&file, None)
            .filter(|t| provider.balance.is_some() && reading.rejected != Some(t.saved_at));
        Ok(Began {
            folder,
            saw: (&reading).into(),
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

    /// Hands over what a writer learned of the account with `id`; dropped when that one is gone or replaced.
    pub fn learn(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        fact: Fact,
    ) -> Result<(), RpcError> {
        self.update_of(provider, name, id, |now| now.learn(provider, fact))
    }

    pub(super) fn stepped(
        &self,
        provider: &Provider,
        name: &str,
        fact: Fact,
    ) -> Result<[Reading; 2], RpcError> {
        let key = format!("{}/{name}", provider.agent);
        let mut stepped = Err(super::bad("no account"));
        self.update(|all| {
            stepped = self.folder(provider, name).map(|_| {
                let now = all.entry(key).or_default();
                let was = now.clone();
                now.learn(provider, fact);
                [was, now.clone()]
            });
        })?;
        stepped
    }

    /// Merges the plan usage a session of the account with `id` reported into what is known now; a report older than that is dropped.
    pub fn quota(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        usage: Usage,
    ) -> Result<(), RpcError> {
        self.learn(provider, name, id, Fact::Quota(usage))
    }

    pub(crate) fn land(
        &self,
        provider: &Provider,
        name: &str,
        began: &Began,
        fact: Fact,
    ) -> Result<(), RpcError> {
        self.update_of(provider, name, began.id.as_deref(), |now| {
            let other = |k: &Token| !self.holds(provider, name, k);
            if began.key.as_ref().is_some_and(other) {
                return;
            }
            let refused = matches!(
                &fact,
                Fact::Checked(Check {
                    balance: Some(Asked::Refused),
                    ..
                })
            );
            if now.land(provider, began, fact) && refused {
                self.refuse(provider, name, now);
            }
        })
    }
}

#[cfg(kani)]
mod laws {
    use super::{Began, Saw, later};

    fn began(turn: u64) -> Began {
        Began {
            folder: None,
            id: None,
            key: None,
            at: kani::any(),
            saw: Saw::default(),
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
    use shed_proto::{Balance, Drift, Provider, Usage};

    use super::{Began, hold};
    use crate::check::month;
    use crate::oauth::{Login, Logins, ResolvedAuth, resolve};
    use crate::store::reading::Held;
    use crate::store::tests::{Temp, add, limited, provider, ready, remove, temp};
    use crate::store::{Asked, Check, Fact, Reading, Said, Store};
    use crate::token::Token;

    fn world(tag: &str) -> (Temp, Store, Provider) {
        let dir = temp(tag);
        let store = Store::beside(&dir.path().join("state.json"));
        (dir, store, provider())
    }

    fn begin(store: &Store, p: &Provider) -> Began {
        store.began(p, "a").expect("began")
    }

    fn lands(store: &Store, p: &Provider, began: &Began, check: Check) {
        let check = Fact::Checked(Check {
            began: began.at,
            saw: began.saw,
            ..check
        });
        store.land(p, "a", began, check).expect("landed");
    }

    fn ends(store: &Store, p: &Provider, began: &Began) {
        let said = Said {
            signed_in: true,
            who: Some("old".into()),
            line: "in as old".into(),
        };
        let status = Some(Ok(said));
        let check = Check {
            status,
            ..Check::default()
        };
        lands(store, p, began, check);
    }

    fn pays(store: &Store, p: &Provider, began: &Began, total: f64) {
        let balance = Balance {
            currency: "CNY".into(),
            total,
            read_at: began.at,
        };
        let balance = Some(Asked::Read(balance, month()));
        let check = Check {
            balance,
            ..Check::default()
        };
        lands(store, p, began, check);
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
        store
            .learn(&p, "a", reading.id.as_deref(), ready(1))
            .expect("dropped");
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
        let later = |at| store.learn(&p, "a", reading.id.as_deref(), ready(at));
        later(began.at).expect("kept");
        assert!(store.reading(&p, "a").signed_in, "its own reading counts");
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        ends(&store, &p, &began);
        untouched(&store, &p);
        later(began.at).expect("dropped");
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
        let failed = || {
            let status = Some(Err("not read".into()));
            let check = Check {
                status,
                ..Check::default()
            };
            lands(&store, &p, &newer, check);
        };
        failed();
        pays(&store, &p, &older, 3.0);
        failed();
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
        (store.land(&p, "a", &begin(&store, &p), limited(900))).expect("limited");
        let mut want = serde_json::to_value(store.reading(&p, "a")).expect("json");
        for (at, pct, now) in [(200, 20, (200, 20)), (120, 12, (200, 20))] {
            quota(at, pct).expect("a report");
            want["usage"] = serde_json::to_value(used(now.0, now.1)).expect("json");
            let read = serde_json::to_value(store.reading(&p, "a")).expect("json");
            assert_eq!(read, want, "at {at}");
        }
    }

    fn hits(began: &Began, usage: Option<Usage>) -> Fact {
        Fact::Limited {
            at: began.at,
            until: began.at + 900,
            guess: true,
            note: None,
            usage,
        }
    }

    #[test]
    fn bug_904_a_limit_found_before_a_newer_check_goes_only_when_that_one_read_it_under() {
        for (tag, signed_in, read, holds) in [
            ("full", true, Some(Ok(100)), true),
            ("no-probe", true, None, true),
            ("failed", true, Some(Err("401".to_owned())), true),
            ("signed-out", false, None, true),
            ("under", true, Some(Ok(40)), false),
        ] {
            let (_dir, store, p) = world(&format!("keep-limit-{tag}"));
            store.add(&p, &add("a", None)).expect("added");
            let (hit, newer) = (begin(&store, &p), begin(&store, &p));
            let said = Said {
                signed_in,
                ..Said::default()
            };
            let check = Check {
                status: Some(Ok(said)),
                usage: read.map(|r| r.map(|pct| used(newer.at, pct))),
                ..Check::default()
            };
            lands(&store, &p, &newer, check);
            let was = store.reading(&p, "a");
            store.land(&p, "a", &hit, hits(&hit, None)).expect("landed");
            let now = store.reading(&p, "a");
            let until = holds.then_some(hit.at + 900);
            assert_eq!(now.limited_until, until, "{tag}");
            assert_eq!((now.signed_in, now.turn), (signed_in, was.turn), "{tag}");
            assert_eq!((now.usage, now.checked_at), (was.usage, was.checked_at));
            pays(&store, &p, &hit, 1.0);
            assert_eq!(paid(&store, &p).0, None, "{tag}: an older check landed");
        }
    }

    #[test]
    fn a_limit_brings_back_no_older_usage_and_loses_none_of_a_newer_one() {
        let (_dir, store, p) = world("keep-limit-usage");
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let mut known = used(200, 100);
        (known.windows[0].resets_at, known.extra) = (Some(9_000), Some(true));
        let quota = store.quota(&p, "a", id.as_deref(), known.clone());
        quota.expect("quota");
        for (at, pct, read_at, used_pct) in [(100, 30, 200, 100), (300, 50, 300, 50)] {
            let began = begin(&store, &p);
            let fact = hits(&began, Some(used(at, pct)));
            store.land(&p, "a", &began, fact).expect("landed");
            (known.read_at, known.windows[0].used_pct) = (read_at, used_pct);
            assert_eq!(store.reading(&p, "a").usage.as_ref(), Some(&known), "{at}");
        }
    }

    #[test]
    fn a_drift_check_gives_way_only_to_a_newer_one() {
        let (_dir, store, p) = world("keep-drift");
        store.add(&p, &add("a", None)).expect("added");
        let (older, newer) = (begin(&store, &p), begin(&store, &p));
        ends(&store, &p, &newer);
        let drifts = |began: &Began, drift| {
            let landed = store.land(&p, "a", began, Fact::Drift(drift));
            landed.expect("landed");
            store.reading(&p, "a").drift
        };
        let found = Some(Drift::Drifted);
        assert_eq!(drifts(&older, Drift::Drifted), found, "no other told it");
        assert_eq!(drifts(&newer, Drift::Clear), Some(Drift::Clear));
        assert_eq!(drifts(&older, Drift::Drifted), Some(Drift::Clear));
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
