use shed_accounts::choice::{fullest, pick, rank, usable};
use shed_proto::flow::Flow;
use shed_proto::flow::account::State;
use shed_proto::{Account, AccountEnd, Drift, EndPhase, ErrorCode, RpcError, Usage, Window};

const NOW: u64 = 1_000;

fn usage(windows: &[(u32, Option<u64>)]) -> Usage {
    let window = |&(used_pct, resets_at): &(u32, Option<u64>)| Window {
        id: "5h".into(),
        used_pct,
        resets_at,
    };
    Usage {
        windows: windows.iter().map(window).collect(),
        read_at: 900,
        extra: None,
    }
}

fn account(name: &str, state: State) -> Account {
    Account {
        provider: "fake".into(),
        name: name.into(),
        flow: Some(Flow {
            state,
            since: 0,
            row: String::new(),
            stuck: None,
        }),
        ..Account::default()
    }
}

fn ready(name: &str, used: u32) -> Account {
    Account {
        usage: Some(usage(&[(used, None)])),
        ..account(name, State::SignedIn)
    }
}

fn ending(name: &str, phase: EndPhase) -> Account {
    Account {
        ends: Some(AccountEnd {
            on: String::new(),
            phase,
        }),
        ..ready(name, 0)
    }
}

fn refused(code: ErrorCode, why: &str) -> Result<String, RpcError> {
    Err(RpcError::new(code, why))
}

#[test]
fn a_window_counts_until_the_second_it_resets() {
    let full = |windows: &[(u32, Option<u64>)]| fullest(&usage(windows), NOW);
    assert_eq!(full(&[]), None);
    assert_eq!(full(&[(40, None)]), Some((40, None)));
    assert_eq!(full(&[(40, Some(NOW + 1))]), Some((40, Some(NOW + 1))));
    assert_eq!(full(&[(40, Some(NOW))]), Some((0, Some(NOW))));
    assert_eq!(full(&[(40, Some(NOW - 1))]), Some((0, Some(NOW - 1))));
    let three = [(90, Some(NOW)), (30, Some(NOW + 5)), (20, None)];
    assert_eq!(full(&three), Some((30, Some(NOW + 5))));
}

#[test]
fn auto_skips_an_account_from_the_day_before_it_ends() {
    let from = |phase| pick(&[ending("a", phase), ready("b", 90)], None, NOW);
    assert_eq!(from(EndPhase::Ends), Ok("a".to_owned()));
    assert_eq!(from(EndPhase::Ending), Ok("b".to_owned()));
    assert_eq!(from(EndPhase::Ended), Ok("b".to_owned()));
    let setup = Account {
        setup: vec!["skills".into()],
        ..ready("a", 0)
    };
    let picked = pick(&[setup, ready("b", 90)], None, NOW);
    assert_eq!(picked, Ok("b".to_owned()));
}

#[test]
fn a_reading_over_100_is_no_headroom_and_no_reading_is_all_of_it() {
    let busy = |a: Account, runs| Account { runs, ..a };
    let over = [busy(ready("a", 130), 2), busy(ready("b", 100), 1)];
    assert_eq!(pick(&over, None, NOW), Ok("b".to_owned()));
    let unread = [ready("a", 1), account("b", State::SignedIn)];
    assert_eq!(pick(&unread, None, NOW), Ok("b".to_owned()));
}

#[test]
fn no_pick_names_the_first_reset_or_the_login_command() {
    let limited = |name, at| Account {
        limited_until: Some(at),
        ..account(name, State::AtLimit)
    };
    let every = [
        limited("a", 3_000),
        limited("b", 2_000),
        limited("c", 2_500),
    ];
    let first = |at| {
        let why = format!("every account is limited; the first resets at {at} (unix seconds)");
        refused(ErrorCode::AccountLimited, &why)
    };
    assert_eq!(pick(&every, None, NOW), first(2_000));
    assert_eq!(pick(&every, Some("b"), NOW), first(2_500));
    let none = refused(
        ErrorCode::NoAccount,
        "auto has no named account to pick: `shed account add`",
    );
    assert_eq!(pick(&[], None, NOW), none);
    assert_eq!(pick(&[ready("a", 0)], Some("a"), NOW), none);
    assert_eq!(
        pick(&[account("a", State::SignedOut)], None, NOW),
        refused(
            ErrorCode::AccountSignedOut,
            "every account is signed out: `shed account login fake <name>`",
        )
    );
}

#[test]
fn a_refused_account_is_named_with_why() {
    let drifted = Account {
        drift: Some(Drift::Drifted),
        ..account("a", State::SignedOut)
    };
    let setup = Account {
        setup: vec!["skills".into()],
        ..ready("a", 0)
    };
    let unread = Account {
        flow: None,
        ..ready("a", 0)
    };
    for (a, code, why) in [
        (
            ready("default", 0),
            ErrorCode::InvalidParams,
            "fake/default default: auto never picks it",
        ),
        (
            account("a", State::AtLimit),
            ErrorCode::AccountLimited,
            "fake/a is limited",
        ),
        (
            account("a", State::Switched),
            ErrorCode::AccountLimited,
            "fake/a is limited",
        ),
        (drifted, ErrorCode::AccountSignedOut, "fake/a has drifted"),
        (
            account("a", State::SignedOut),
            ErrorCode::AccountSignedOut,
            "fake/a is signed out",
        ),
        (unread, ErrorCode::AccountSignedOut, "fake/a is signed out"),
        (setup, ErrorCode::AccountSetup, "fake/a holds a setup"),
    ] {
        assert_eq!(usable(&a), Err(RpcError::new(code, why)));
    }
}

#[test]
fn a_list_ranks_default_then_who_auto_may_pick_then_each_tie_break() {
    let preferred = |a: Account| Account {
        preferred: true,
        ..a
    };
    let runs = |a: Account, runs| Account { runs, ..a };
    let want = [
        account("default", State::SignedOut),
        preferred(ready("z", 95)),
        ready("y", 10),
        runs(ready("x", 50), 1),
        runs(ready("a", 50), 2),
        runs(ready("b", 50), 2),
        preferred(account("k", State::SignedOut)),
        ending("c", EndPhase::Ended),
    ];
    let mut listed = want.clone();
    for _ in 0..want.len() {
        listed.rotate_left(1);
        rank(&mut listed, NOW);
        assert_eq!(listed, want);
        listed.reverse();
    }
}
