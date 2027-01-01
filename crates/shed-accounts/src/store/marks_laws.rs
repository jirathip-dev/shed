use super::*;

fn some<T>(value: impl FnOnce() -> T) -> Option<T> {
    kani::any::<bool>().then(value)
}

fn any_marks() -> Marks {
    Marks {
        signed_in: kani::any(),
        checked_at: kani::any(),
        used_at: kani::any(),
        paid_at: kani::any(),
        limited_until: kani::any(),
        limits: kani::any(),
        rejected: kani::any(),
        preferred: kani::any(),
        fault: some(|| Fault {
            at: kani::any(),
            tries: kani::any(),
            tried_at: kani::any(),
        }),
        unanswered: some(|| Unanswered {
            at: kani::any(),
            tries: kani::any(),
        }),
    }
}

fn any_answer() -> Answer<bool> {
    match kani::any::<u8>() {
        0 => Answer::NotAsked,
        1 => Answer::Failed,
        _ => Answer::Said(kani::any()),
    }
}

fn any_told() -> Told {
    let at = kani::any();
    match kani::any::<u8>() {
        0 => Told::Checked {
            began: at,
            saw: Saw {
                checked_at: kani::any(),
                limits: kani::any(),
            },
            balance: any_answer(),
            status: any_answer(),
            usage: any_answer(),
        },
        1 => Told::Limited {
            at,
            until: kani::any(),
            guess: kani::any(),
            used_at: kani::any(),
        },
        2 => Told::Quota { used_at: at },
        3 => Told::Refused(at),
        4 => Told::Preferred(kani::any()),
        5 => Told::Fault {
            at,
            saved_at: kani::any(),
        },
        _ => Told::Other,
    }
}

#[kani::proof]
fn a_limit_goes_only_by_a_later_probe_under_it() {
    let (was, told) = (any_marks(), any_told());
    let next = was.after(kani::any(), told);
    match told {
        Told::Limited {
            at, until, guess, ..
        } => {
            let known = guess && was.limited_until > Some(at);
            let end = if known {
                was.limited_until
            } else {
                Some(until)
            };
            assert_eq!(next.limited_until, end);
            assert_ne!(next.limits, was.limits);
        }
        Told::Checked { saw, usage, .. } if next.limited_until != was.limited_until => {
            assert_eq!(next.limited_until, None);
            assert_eq!(usage, Answer::Said(true));
            assert_eq!(saw.limits, was.limits);
            assert_eq!(next.limits, was.limits);
        }
        _ => {
            assert_eq!(next.limited_until, was.limited_until);
            assert_eq!(next.limits, was.limits);
        }
    }
}

#[kani::proof]
fn a_refusal_and_a_preference_change_only_by_their_own_fact() {
    let (was, told) = (any_marks(), any_told());
    let next = was.after(kani::any(), told);
    let refused = match told {
        Told::Refused(at) => Some(at),
        _ => was.rejected,
    };
    let preferred = match told {
        Told::Preferred(preferred) => preferred,
        _ => was.preferred,
    };
    assert_eq!((next.rejected, next.preferred), (refused, preferred));
}

#[kani::proof]
fn a_login_error_goes_only_by_something_later_that_worked() {
    let (was, told) = (any_marks(), any_told());
    let by_usage = kani::any();
    let next = was.after(by_usage, told);
    let worked = was.worked(by_usage).max(next.worked(by_usage));
    match (told, was.fault, next.fault) {
        (Told::Fault { at, .. }, _, None) => assert!(worked > Some(at)),
        (Told::Fault { at, .. }, _, Some(fault)) => assert_eq!(fault.at, at),
        (_, Some(was), None) => assert!(worked > Some(was.at)),
        (_, Some(was), Some(next)) => {
            assert_eq!(next.at, was.at);
            assert!(next.tries >= was.tries);
            if next != was {
                assert!(next.tried_at >= Some(was.at));
            }
        }
        (_, None, fault) => assert!(fault.is_none()),
    }
}

#[kani::proof]
fn an_older_reading_never_replaces_a_newer_one() {
    let (was, told) = (any_marks(), any_told());
    let next = was.after(kani::any(), told);
    match told {
        Told::Checked { began, saw, .. } => {
            let later = was.checked_at > Some(began);
            assert!(!later || was.checked_at == saw.checked_at || next == faultless(was, next));
            assert!(next.used_at >= was.used_at || was.used_at <= Some(began));
        }
        _ => {
            assert_eq!(next.checked_at, was.checked_at);
            assert_eq!(next.paid_at, was.paid_at);
            assert!(next.used_at >= was.used_at);
        }
    }
}

fn faultless(was: Marks, next: Marks) -> Marks {
    Marks {
        fault: next.fault,
        ..was
    }
}
