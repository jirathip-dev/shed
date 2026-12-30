use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use shed_accounts::store::SLOWEST;
use shed_accounts::{Store, check, choice};
use shed_core::clock::{self, Hands};
use shed_core::host::{self, Host};
use shed_proto::flow::account::State;
use shed_proto::{Account, AccountAdd, BalanceProbe, Provider, UsageProbe, WindowRead};

use crate::support::Temp;

const STATUS: &str = "test -f \"$FAKE_HOME/in\" && echo in";
pub(crate) const USED: &str = "Session: 40% used, resets in 2h";

pub(crate) struct World {
    _dir: Temp,
    pub(crate) store: Store,
    pub(crate) provider: Provider,
    pub(crate) folder: PathBuf,
    hands: Hands,
}

pub(crate) fn on_a_clock(name: &str, provider: Provider, test: impl AsyncFnOnce(World)) {
    let hands = Hands::default();
    let path = std::env::var_os("PATH").expect("PATH");
    let vars = [("PATH".into(), path)].into();
    let host = Host::new(vars, ("".into(), "/".into()), Some(hands.clone()));
    let dir = Temp::new(name);
    let store = Store::beside(&dir.0.join("state.json"));
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = runtime.enable_all().build().expect("runtime");
    host::within(Some(host), || {
        let key = provider.config_dir_var.is_none().then(|| {
            let key = dir.0.join("key");
            std::fs::write(&key, "k").expect("write");
            std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).expect("chmod");
            key
        });
        let add = AccountAdd {
            provider: "fake".into(),
            name: "work".into(),
            token_file: key,
            ..AccountAdd::default()
        };
        let folder = store.add(&provider, &add).expect("added").folder;
        let folder = folder.unwrap_or_else(|| dir.0.clone());
        runtime.block_on(test(World {
            _dir: dir,
            store,
            provider,
            folder,
            hands,
        }));
    });
}

pub(crate) fn only_status() -> Provider {
    Provider {
        agent: "fake".into(),
        config_dir_var: Some("FAKE_HOME".into()),
        status: Some(STATUS.into()),
        ..Provider::default()
    }
}

pub(crate) fn with_usage() -> Provider {
    Provider {
        usage: Some(UsageProbe {
            command: "echo x >> \"$FAKE_HOME/probed\"; cat \"$FAKE_HOME/usage\"".into(),
            env: [].into(),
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
        }),
        ..only_status()
    }
}

pub(crate) fn with_balance() -> Provider {
    Provider {
        balance: Some(Box::new(BalanceProbe {
            url: "file:///nowhere".into(),
            auth: "Authorization: Bearer {token}".into(),
            currency: vec!["currency".into()],
            total: vec!["total".into()],
            fresh: 600,
        })),
        ..only_status()
    }
}

fn only_a_key() -> Provider {
    Provider {
        config_dir_var: None,
        token_var: Some("FAKE_API_KEY".into()),
        status: None,
        ..with_balance()
    }
}

fn records() -> [(&'static str, Provider); 3] {
    [
        ("usage", with_usage()),
        ("balance", with_balance()),
        ("status", only_status()),
    ]
}

pub(crate) fn state(account: &Account) -> Option<State> {
    account.flow.as_ref().map(|f| f.state)
}

impl World {
    pub(crate) fn set(&self, file: &str, text: &str) {
        std::fs::write(self.folder.join(file), text).expect("write");
    }

    pub(crate) fn unset(&self, file: &str) {
        std::fs::remove_file(self.folder.join(file)).expect("rm");
    }

    pub(crate) fn account(&self) -> Account {
        self.store.account(&self.provider, "work").expect("account")
    }

    pub(crate) async fn check(&self) -> Account {
        let home = Path::new("/");
        let read = check::status(&self.store, &self.provider, "work", home).await;
        read.expect("status")
    }

    pub(crate) fn session_fails(&self) -> u64 {
        let now = clock::unix_now();
        let id = self.store.reading(&self.provider, "work").id;
        let marked = (self.store).unauthed(&self.provider, "work", id.as_deref(), "s", now);
        marked.expect("marked");
        now
    }

    pub(crate) fn later(&self, secs: u64) {
        self.hands.jump(Duration::from_secs(secs));
    }

    pub(crate) fn picked(&self) -> bool {
        let all = self.store.ls(&self.provider);
        choice::pick(&all, None, clock::unix_now()).is_ok_and(|n| n == "work")
    }

    pub(crate) fn waits_until(&self, at: u64) {
        let account = self.account();
        assert!(
            !check::stale(&self.provider, &account, at - 1),
            "{account:?}"
        );
        assert!(check::stale(&self.provider, &account, at), "{account:?}");
    }
}

#[test]
fn bug_929_a_login_error_ends_with_a_check_a_minute_later_that_shows_the_login_works() {
    for (name, provider) in records() {
        on_a_clock(&format!("again-{name}"), provider, async |w| {
            w.set("in", "");
            w.set("usage", USED);
            assert_eq!(state(&w.check().await), Some(State::SignedIn), "{name}");
            assert!(w.picked(), "{name}");
            w.later(10);
            let at = w.session_fails();
            assert_eq!(state(&w.account()), Some(State::SignedOut), "{name}");
            assert!(!w.picked(), "{name}");
            w.waits_until(at + 60);
            w.later(60);
            let back = w.check().await;
            assert_eq!(state(&back), Some(State::SignedIn), "{name}");
            assert_eq!(back.retry_at, None, "{name}");
            assert!(w.picked(), "{name}");
        });
    }
}

#[test]
fn with_a_usage_probe_status_alone_does_not_end_a_login_error_and_the_checks_back_off() {
    on_a_clock("again-broken", with_usage(), async |w| {
        w.set("in", "");
        w.set("usage", USED);
        w.check().await;
        w.set("usage", "not logged in");
        w.later(10);
        let mut last = w.session_fails();
        for wait in [60, 120, 240, 480, 960, SLOWEST, SLOWEST] {
            assert_eq!(w.account().retry_at, Some(last + wait));
            w.waits_until(last + wait);
            w.later(5);
            w.session_fails();
            assert_eq!(w.account().retry_at, Some(last + wait), "a second error");
            w.later(wait);
            let read = w.check().await;
            assert_eq!(state(&read), Some(State::SignedOut), "{read:?}");
            assert!(read.line.starts_with("auth required"), "{}", read.line);
            assert!(!w.picked());
            let mark = w.store.reading(&w.provider, "work").unauthed;
            last = mark.and_then(|m| m.tried_at).expect("a try");
        }
        w.set("usage", USED);
        w.later(SLOWEST);
        assert_eq!(state(&w.check().await), Some(State::SignedIn));
        w.set("usage", "no answer");
        w.later(300);
        let read = w.check().await;
        assert_eq!(state(&read), Some(State::SignedIn), "it stays ended");
        assert_eq!(read.usage, None);
        let at = w.session_fails();
        w.waits_until(at + 60);
    });
}

#[test]
fn a_login_error_on_an_account_that_is_only_a_key_ends_with_a_later_balance() {
    on_a_clock("again-key", only_a_key(), async |mut w| {
        let url = format!("file://{}", w.folder.join("balance").display());
        w.provider.balance.as_mut().expect("a probe").url = url;
        let paid = r#"{"currency":"CNY","total":"5.00"}"#;
        w.set("balance", paid);
        let read = w.check().await;
        assert!(read.balance.is_some(), "{read:?}");
        assert!(w.picked());
        w.unset("balance");
        w.later(10);
        let mut last = w.session_fails();
        for wait in [60, 120, 240, 480, 960, SLOWEST, SLOWEST] {
            assert_eq!(w.account().retry_at, Some(last + wait));
            w.waits_until(last + wait);
            w.later(wait);
            let read = w.check().await;
            assert_eq!(state(&read), Some(State::SignedOut), "{read:?}");
            assert!(read.balance.is_some(), "the balance from before the error");
            assert!(!w.picked());
            let mark = w.store.reading(&w.provider, "work").unauthed;
            last = mark.and_then(|m| m.tried_at).expect("a try");
        }
        w.set("balance", paid);
        w.later(SLOWEST);
        let back = w.check().await;
        assert_eq!(state(&back), Some(State::SignedIn), "{back:?}");
        assert_eq!(back.retry_at, None);
        assert!(w.picked());
        w.waits_until(back.checked_at.expect("checked") + 600);
    });
}

#[test]
fn bug_929_a_status_that_says_signed_out_is_read_again_every_half_hour_until_a_login_elsewhere() {
    for (name, provider) in records() {
        on_a_clock(&format!("again-out-{name}"), provider, async |w| {
            w.set("usage", USED);
            let never = w.account();
            assert!(check::stale(&w.provider, &never, 0), "{name}: never read");
            let out = w.check().await;
            assert_eq!(state(&out), Some(State::SignedOut), "{name}");
            w.waits_until(out.checked_at.expect("checked") + SLOWEST);
            w.session_fails();
            w.later(60);
            let out = w.check().await;
            assert_eq!(state(&out), Some(State::SignedOut), "{name}");
            w.waits_until(out.checked_at.expect("checked") + SLOWEST);
            assert!(!w.folder.join("probed").exists(), "{name}");
            w.set("in", "");
            w.later(SLOWEST);
            assert_eq!(state(&w.check().await), Some(State::SignedIn), "{name}");
            assert!(w.picked(), "{name}");
            w.unset("in");
            w.later(SLOWEST);
            assert_eq!(state(&w.check().await), Some(State::SignedOut), "{name}");
        });
    }
}

#[test]
fn a_signed_in_account_is_read_again_at_its_probes_pace_or_every_half_hour_without_one() {
    for ((name, provider), wait) in records().into_iter().zip([300, 600, SLOWEST]) {
        on_a_clock(&format!("again-in-{name}"), provider, async |w| {
            w.set("in", "");
            w.set("usage", USED);
            let read = w.check().await;
            w.waits_until(read.checked_at.expect("checked") + wait);
            let none = Provider {
                status: None,
                usage: None,
                balance: None,
                ..w.provider.clone()
            };
            assert!(!check::stale(&none, &read, u64::MAX), "nothing to run");
        });
    }
}

const HELD: &str = "test -f \"$FAKE_HOME/in\"; is=$?; : > \"$FAKE_HOME/began\"\n\
                    until test -f \"$FAKE_HOME/go\"; do sleep 0.02; done; echo read; exit $is";

async fn began(w: &World) {
    let file = w.folder.join("began");
    let there = move || clock::poll(clock::PATIENCE, || file.exists());
    let there = tokio::task::spawn_blocking(there).await;
    assert!(there.expect("joined"), "the check began");
}

#[test]
fn a_login_error_during_a_check_is_not_lost_to_it() {
    for (name, provider) in records() {
        let provider = Provider {
            status: Some(HELD.into()),
            ..provider
        };
        on_a_clock(&format!("again-during-{name}"), provider, async |w| {
            w.set("in", "");
            w.set("usage", USED);
            let fails = async {
                began(&w).await;
                w.later(5);
                let at = w.session_fails();
                w.set("go", "");
                at
            };
            let (read, at) = tokio::join!(w.check(), fails);
            assert_eq!(state(&read), Some(State::SignedOut), "{name}");
            w.waits_until(at + 60);
        });
    }
}

#[test]
fn a_check_that_ends_after_a_later_one_does_not_undo_it() {
    let provider = Provider {
        status: Some(HELD.into()),
        ..only_status()
    };
    on_a_clock("again-overtaken", provider, async |w| {
        let quick = Provider {
            status: Some(STATUS.into()),
            ..w.provider.clone()
        };
        let login = async {
            began(&w).await;
            w.later(5);
            w.set("in", "");
            let read = check::status(&w.store, &quick, "work", Path::new("/")).await;
            w.set("go", "");
            read.expect("status")
        };
        let (late, read) = tokio::join!(w.check(), login);
        assert_eq!(state(&read), Some(State::SignedIn));
        assert_eq!(late, read);
    });
}
