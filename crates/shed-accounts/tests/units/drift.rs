use std::os::unix::fs::PermissionsExt as _;

use shed_accounts::check;
use shed_accounts::store::{Check, Fact, SLOWEST, Said};
use shed_core::clock;
use shed_proto::flow::account::State;
use shed_proto::{Account, CredentialsRecord, Drift, Provider};

use crate::again::{USED, World, on_a_clock, only_status, state, with_balance, with_usage};

const NOTE: &str = "in · login.json holds another login; the one in use works";

fn two_copies(w: &mut World) {
    let item = w.folder.join("item").display().to_string();
    w.provider.login = Some("fake auth login".into());
    w.provider.credentials = Some(CredentialsRecord {
        file: "login.json".into(),
        default_dir: ".fake".into(),
        service: "Fake".into(),
        folder_hash: 8,
        keychain: vec!["cat".into(), item],
        missing: 1,
    });
    w.set("in", "");
    w.set("usage", USED);
    w.set("login.json", "cred-old-3e1f");
    w.set("item", "cred-new-8b2d");
}

fn asks_for_a_login(w: &World, read: &Account) {
    assert_eq!(state(read), Some(State::SignedOut), "{read:?}");
    assert_eq!(read.drift, Some(Drift::Drifted));
    assert!(read.drifted());
    let folder = w.folder.display();
    assert_eq!(
        read.line,
        format!(
            "keychain and login.json disagree: run FAKE_HOME='{folder}' fake auth login in a \
             Terminal on this Mac's desktop session"
        )
    );
    assert!(!w.picked());
}

fn in_use(w: &World, read: &Account) {
    assert_eq!(state(read), Some(State::SignedIn), "{read:?}");
    assert_eq!((read.drift, read.drifted()), (Some(Drift::Drifted), false));
    assert_eq!(read.line, NOTE);
    assert!(w.picked());
}

#[test]
fn bug_930_an_old_file_beside_a_login_that_a_usage_reading_shows_to_work_is_only_a_note() {
    on_a_clock("drift-works", with_usage(), async |mut w| {
        two_copies(&mut w);
        in_use(&w, &w.check().await);
        w.set("usage", "not logged in");
        w.later(300);
        let read = w.check().await;
        asks_for_a_login(&w, &read);
        w.waits_until(read.checked_at.expect("checked") + 300);
        w.set("usage", USED);
        w.later(300);
        in_use(&w, &w.check().await);
        w.later(10);
        w.session_fails();
        asks_for_a_login(&w, &w.account());
        w.later(60);
        in_use(&w, &w.check().await);
        w.unset("in");
        w.later(300);
        let out = w.check().await;
        assert!(out.usage.is_some(), "the reading it had");
        asks_for_a_login(&w, &out);
        w.set("in", "");
        w.unset("login.json");
        w.later(300);
        let one = w.check().await;
        assert_eq!(one.drift, Some(Drift::Clear));
        assert_eq!(one.line, "in");
        let kept = w
            .folder
            .parent()
            .and_then(|p| p.parent())
            .expect("accounts");
        let kept = std::fs::read_to_string(kept.join("accounts.json")).expect("kept");
        assert!(!kept.contains("cred-"), "{kept}");
    });
}

#[test]
fn a_usage_reading_older_than_the_last_check_does_not_show_the_login_works() {
    on_a_clock("drift-old", with_usage(), async |mut w| {
        two_copies(&mut w);
        in_use(&w, &w.check().await);
        let said = Said {
            signed_in: true,
            ..Said::default()
        };
        let later = Fact::Checked(Check {
            began: clock::unix_now() + 1,
            status: Some(Ok(said)),
            ..Check::default()
        });
        let id = w.store.reading(&w.provider, "work").id;
        let read = (w.store).learn(&w.provider, "work", id.as_deref(), later);
        read.expect("kept");
        asks_for_a_login(&w, &w.account());
    });
}

#[test]
fn without_a_usage_probe_two_copies_that_differ_stay_drifted_whatever_the_status_says() {
    for (name, provider, wait) in [
        ("status", only_status(), SLOWEST),
        ("balance", with_balance(), 600),
    ] {
        on_a_clock(&format!("drift-{name}"), provider, async |mut w| {
            two_copies(&mut w);
            let read = w.check().await;
            asks_for_a_login(&w, &read);
            w.waits_until(read.checked_at.expect("checked") + wait);
        });
    }
}

#[test]
fn without_credentials_there_is_no_drift() {
    for provider in [only_status(), with_usage(), with_balance()] {
        on_a_clock("drift-none", provider, async |w| {
            w.set("in", "");
            w.set("usage", USED);
            let read = w.check().await;
            assert_eq!(state(&read), Some(State::SignedIn));
            assert_eq!(read.drift, None);
            assert_eq!(read.line, "in");
        });
    }
}

#[test]
fn a_login_that_wrote_only_the_file_is_refused_though_the_older_item_works() {
    on_a_clock("drift-landed", with_usage(), async |mut w| {
        two_copies(&mut w);
        let home = std::path::Path::new("/");
        let at = |w: &World| check::file_at(&w.provider, Some(&w.folder), home).expect("a time");
        let before = at(&w);
        let read = w.check().await;
        let landed = |w: &World, read, before| check::landed(&w.provider, read, home, before);
        assert_eq!(landed(&w, &read, before), Ok(()), "it wrote the item only");
        w.set("login.json", "cred-new-login");
        let file = w.folder.join("login.json");
        let mut open = std::fs::File::options();
        let file = open.write(true).open(file).expect("open");
        let later = std::time::UNIX_EPOCH + std::time::Duration::from_millis(before + 5);
        file.set_modified(later).expect("mtime");
        assert_eq!(at(&w), before + 5);
        let read = w.check().await;
        in_use(&w, &read);
        let why = landed(&w, &read, before).expect_err("refused").message;
        assert!(why.contains("login wrote login.json but"), "{why}");
        assert!(why.contains("fake auth login in a Terminal"), "{why}");
        w.set("item", "cred-new-login");
        assert_eq!(landed(&w, &w.check().await, before), Ok(()), "both");
        w.unset("login.json");
        assert_eq!(at(&w), 0, "no file");
        assert_eq!(check::file_at(&only_status(), None, home), None);
    });
}

#[test]
fn a_balance_probe_that_does_not_answer_is_no_completed_check() {
    let provider = Provider {
        status: None,
        ..with_balance()
    };
    on_a_clock("drift-no-answer", provider, async |mut w| {
        let answer = w.folder.join("balance");
        let token = w.folder.with_extension("token");
        std::fs::write(&token, "sk-fake-0123456789").expect("token");
        let private = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(&token, private).expect("chmod");
        if let Some(probe) = &mut w.provider.balance {
            probe.url = format!("file://{}", answer.display());
        }
        w.set("balance", r#"{"currency":"CNY","total":"4.5"}"#);
        let read = w.check().await;
        let at = read.checked_at.expect("checked");
        assert_eq!(read.balance.as_ref().map(|b| b.total), Some(4.5));
        assert_eq!(read.retry_at, None);
        w.unset("balance");
        let mut last = at;
        for wait in [600, 60, 120] {
            w.waits_until(last + wait);
            w.later(wait);
            let read = w.check().await;
            assert_eq!(read.checked_at, Some(at), "it did not complete");
            assert_eq!(read.balance.map(|b| b.total), Some(4.5));
            assert_eq!(state(&w.account()), Some(State::SignedIn));
            let tried = w.store.reading(&w.provider, "work").unanswered;
            last = tried.expect("unanswered").at;
        }
        w.set("balance", r#"{"currency":"CNY","total":"4"}"#);
        w.later(240);
        let read = w.check().await;
        assert_eq!((read.checked_at > Some(at), read.retry_at), (true, None));
        w.unset("balance");
        w.later(600);
        assert!(w.check().await.retry_at.is_some());
        std::fs::remove_file(&token).expect("rm token");
        let gone = w.check().await;
        assert_eq!(
            (state(&gone), gone.retry_at),
            (Some(State::SignedOut), None)
        );
        assert!(
            !check::stale(&w.provider, &gone, u64::MAX),
            "nothing to ask"
        );
    });
}
