use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::Index;
use shed_proto::{Balance, Cost, Drift, Money, Tokens, Usage, Window, day_start};

use super::step::step;
use super::{Asked, Check, Fact, Reading, Said, Saw};

const T0: u64 = 1_700_000_000;
const DAYS: [&str; 2] = ["2023-11-14", "2023-11-20"];

#[derive(Debug, Clone)]
struct Learned {
    status: Option<Result<bool, ()>>,
    usage: Option<Result<u32, ()>>,
    balance: Option<Result<u8, ()>>,
    drift: Option<Drift>,
}

#[derive(Debug, Clone)]
enum Op {
    Wait(u64),
    Begin(Learned),
    Land(Index),
    Hit(u64, Option<(u32, u64)>),
    Quota(u32),
    Refuse,
    Key(bool),
    Prefer(bool),
    Spend(usize, u64),
    Fail,
    SignIn,
    End(Option<usize>),
    Warn(usize),
    Age(usize),
}

fn answers<T: Clone + std::fmt::Debug>(
    read: impl Strategy<Value = T>,
) -> impl Strategy<Value = Option<Result<T, ()>>> {
    prop_oneof![
        Just(None),
        Just(Some(Err(()))),
        read.prop_map(|v| Some(Ok(v))),
    ]
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let drift = prop_oneof![
        Just(None),
        Just(Some(Drift::Clear)),
        Just(Some(Drift::Drifted))
    ];
    let learned = (
        answers(any::<bool>()),
        answers(prop_oneof![Just(100_u32), 0..100_u32]),
        answers(0..4_u8),
        drift,
    )
        .prop_map(|(status, usage, balance, drift)| Learned {
            status,
            usage,
            balance,
            drift,
        });
    let read = proptest::option::of((0..101_u32, 0..400_u64));
    let op = prop_oneof![
        3 => (0..200_u64).prop_map(Op::Wait),
        3 => learned.prop_map(Op::Begin),
        4 => any::<Index>().prop_map(Op::Land),
        2 => (1..5_000_u64, read).prop_map(|(secs, read)| Op::Hit(secs, read)),
        1 => (0..101_u32).prop_map(Op::Quota),
        1 => Just(Op::Refuse),
        1 => any::<bool>().prop_map(Op::Key),
        1 => any::<bool>().prop_map(Op::Prefer),
        1 => (0..DAYS.len(), 1..9_u64).prop_map(|(day, n)| Op::Spend(day, n)),
        1 => Just(Op::Fail),
        1 => Just(Op::SignIn),
        1 => proptest::option::of(0..DAYS.len()).prop_map(Op::End),
        1 => (0..DAYS.len()).prop_map(Op::Warn),
        1 => (0..DAYS.len()).prop_map(Op::Age),
    ];
    vec(op, 1..40)
}

fn usage(used_pct: u32, read_at: u64) -> Usage {
    Usage {
        windows: vec![Window {
            id: "5h".into(),
            used_pct,
            resets_at: None,
        }],
        read_at,
        extra: None,
    }
}

fn check(learned: &Learned, began: u64, saw: Saw) -> Check {
    let failed = |()| "failed".to_owned();
    Check {
        began,
        saw,
        balance: learned.balance.map(|read| {
            let balance = |total: u8| Balance {
                currency: "CNY".into(),
                total: total.into(),
                read_at: began,
            };
            read.map_or(Asked::Failed, |t| Asked::Read(balance(t), "2023-11".into()))
        }),
        drift: learned.drift,
        status: learned.status.map(|read| {
            let said = |signed_in| Said {
                signed_in,
                ..Said::default()
            };
            read.map(said).map_err(failed)
        }),
        usage: (learned.usage).map(|read| {
            let paid = |u| Usage {
                extra: Some(true),
                ..usage(u, began)
            };
            read.map(paid).map_err(failed)
        }),
    }
}

#[derive(Default)]
struct Owners {
    limit: Option<u64>,
    hits: u64,
    refused: Option<u64>,
    preferred: bool,
    tokens: [u64; DAYS.len()],
    drops: f64,
    failed: Option<u64>,
}

struct Running {
    check: Check,
    saw: Option<u64>,
    hits: u64,
}

fn undoes_nothing_newer(
    was: &Reading,
    now: &Reading,
    aged: bool,
    read: Option<Usage>,
) -> Result<(), TestCaseError> {
    if aged {
        let kept = Reading {
            daily: was.daily.clone(),
            ..now.clone()
        };
        let json = |r: &Reading| serde_json::to_value(r).expect("json");
        prop_assert_eq!(json(&kept), json(was), "an old day took more than itself");
    }
    if let (Some(read), Some(known)) = (read, &was.usage) {
        let now = now.usage.as_ref().expect("a reading");
        prop_assert!(now.extra >= known.extra, "a limit's reading lost the rest");
        if known.read_at > read.read_at {
            prop_assert_eq!(now, known, "an older reading replaced a newer one");
        }
    }
    Ok(())
}

proptest! {
    #[test]
    fn prop_no_order_of_writers_loses_what_one_of_them_learned(by_usage: bool, ops in ops()) {
        let (mut now, mut held, mut own) = (T0, Reading::default(), Owners::default());
        let mut running: Vec<Running> = Vec::new();
        for op in ops {
            let was = held.clone();
            let fact = match op {
                Op::Wait(secs) => {
                    now += secs;
                    continue;
                }
                Op::Begin(learned) => {
                    running.push(Running {
                        check: check(&learned, now, (&held).into()),
                        saw: held.checked_at,
                        hits: own.hits,
                    });
                    continue;
                }
                Op::Land(_) if running.is_empty() => continue,
                Op::Land(at) => {
                    let Running { check, saw, hits } = running.remove(at.index(running.len()));
                    let stale = was.checked_at != saw && was.checked_at > Some(check.began);
                    let under = matches!(&check.usage, Some(Ok(u)) if u.windows[0].used_pct < 100);
                    if !stale && under && hits == own.hits {
                        own.limit = None;
                    }
                    if let (false, Some(Asked::Read(b, _)), Some(old)) = (stale, &check.balance, &was.balance) {
                        own.drops += (old.total - b.total).max(0.0);
                    }
                    Fact::Checked(check)
                }
                Op::Hit(secs, read) => {
                    (own.limit, own.hits) = (Some(now + secs), own.hits + 1);
                    let usage = read.map(|(used, ago)| usage(used, now - ago));
                    Fact::Limited { at: now, until: now + secs, guess: false, note: None, usage }
                }
                Op::Quota(used) => Fact::Quota(usage(used, now)),
                Op::Refuse => {
                    own.refused = Some(now);
                    Fact::Refused(now)
                }
                Op::Key(paid) => {
                    if paid {
                        running.clear();
                    }
                    own.refused = None;
                    Fact::Keyed { paid }
                }
                Op::Prefer(preferred) => {
                    own.preferred = preferred;
                    Fact::Preferred(preferred)
                }
                Op::Spend(day, input) => {
                    own.tokens[day] += input;
                    let cost = Some(Money { amount: 0.5, currency: "USD".into() });
                    let tokens = Tokens { input, ..Tokens::default() };
                    Fact::Spent { agent: "a".into(), day: DAYS[day].into(), tokens, cost, monthly: true }
                }
                Op::Fail => {
                    own.failed = Some(now);
                    Fact::Unauthed { session: "s".into(), at: now, saved_at: None }
                }
                Op::SignIn => Fact::SignedIn(now),
                Op::End(day) => Fact::Ends(day.map(|d| DAYS[d].into())),
                Op::Warn(day) => Fact::Warned(DAYS[day].into()),
                Op::Age(day) => {
                    own.tokens[..day].fill(0);
                    Fact::Aged(day_start(DAYS[day]).expect("a day"))
                }
            };
            let ends = matches!(fact, Fact::SignedIn(_) | Fact::Ends(_) | Fact::Warned(_));
            let rekeyed = matches!(fact, Fact::Keyed { paid: true });
            let aged = matches!(fact, Fact::Aged(_));
            let read = match &fact {
                Fact::Limited { usage, .. } => usage.clone(),
                _ => None,
            };
            held = step(by_usage && !aged, was.clone(), fact);
            undoes_nothing_newer(&was, &held, aged, read)?;
            prop_assert_eq!(held.limited_until, own.limit, "a limit is lost or comes back");
            prop_assert_eq!(held.rejected, own.refused);
            prop_assert_eq!(held.preferred, own.preferred);
            prop_assert!(ends || held.ends == was.ends);
            prop_assert!(rekeyed || held.checked_at >= was.checked_at, "the last check goes back");
            let read_at = |r: &Reading| r.usage.as_ref().map(|u| u.read_at);
            prop_assert!(read_at(&held).is_none() || read_at(&held) >= read_at(&was));
            let counted: u64 = held.daily.values().flat_map(|d| d.values()).map(|u| u.tokens.input).sum();
            prop_assert_eq!(counted, own.tokens.iter().sum::<u64>());
            let fell = match held.fell.as_ref().map(|s| &s.cost) {
                Some(Cost::Known(m)) => m.amount,
                _ => 0.0,
            };
            prop_assert!((fell - own.drops).abs() < 1e-9, "{fell} of {}", own.drops);
            if let (Some(failed), None) = (own.failed, &held.unauthed) {
                let seen = held.worked(by_usage).max(was.worked(by_usage));
                prop_assert!(rekeyed || was.unauthed.is_none() || seen > Some(failed), "no proof ended a login error");
            }
            prop_assert!(held.unauthed.as_ref().is_none_or(|u| Some(u.at) == own.failed));
        }
    }
}
