use super::*;
use shed_proto::{AccountEnd, Window, flow::Flow};

fn any_account(name: &str) -> Account {
    let states = [
        State::SignedOut,
        State::SignedIn,
        State::AtLimit,
        State::Switched,
    ];
    let flow = kani::any::<bool>().then(|| Flow {
        state: states[kani::any_where(|i: &usize| *i < 4)],
        since: 0,
        row: String::new(),
        stuck: None,
    });
    let phases = [EndPhase::Ends, EndPhase::Ending, EndPhase::Ended];
    let ends = kani::any::<bool>().then(|| AccountEnd {
        on: String::new(),
        phase: phases[kani::any_where(|i: &usize| *i < 3)],
    });
    Account {
        name: name.to_owned(),
        flow,
        ends,
        preferred: kani::any(),
        runs: kani::any(),
        setup: if kani::any() {
            vec![String::new()]
        } else {
            Vec::new()
        },
        ..Account::default()
    }
}

fn any_usage(now: u64) -> (Usage, u32) {
    let (u1, r1, u2, r2): (u32, Option<u64>, u32, Option<u64>) =
        (kani::any(), kani::any(), kani::any(), kani::any());
    let window = |used_pct, resets_at| Window {
        id: String::new(),
        used_pct,
        resets_at,
    };
    let usage = Usage {
        windows: vec![window(u1, r1), window(u2, r2)],
        read_at: 0,
        extra: None,
    };
    let eff = |u: u32, r: Option<u64>| if r.is_some_and(|t| t <= now) { 0 } else { u };
    (usage, eff(u1, r1).max(eff(u2, r2)))
}

fn with_usage(name: &str, now: u64) -> (Account, u32) {
    let mut a = any_account(name);
    let mut max_u = 0;
    if kani::any() {
        let (usage, m) = any_usage(now);
        assert_eq!(fullest(&usage, now).map(|w| w.0), Some(m));
        a.usage = Some(usage);
        max_u = m;
    }
    let h = headroom(&a, now);
    assert_eq!(h, 100u32.saturating_sub(max_u));
    assert!(h <= 100);
    (a, h)
}

#[kani::proof]
#[kani::unwind(9)]
fn headroom_is_bounded_and_ranking_respects_priority() {
    use std::cmp::Ordering::{Greater, Less};
    let now: u64 = kani::any();
    let swap: bool = kani::any();
    let (na, nb) = if swap { ("b", "a") } else { ("a", "b") };
    let (a, ha) = with_usage(na, now);
    let (b, hb) = with_usage(nb, now);
    let (ka, kb) = (key(&a, now), key(&b, now));
    let def = any_account(DEFAULT);
    assert!(!candidate(&def));
    assert_eq!(key(&def, now).cmp(&ka), Less);
    let first = |a_first: bool| if a_first { Less } else { Greater };
    let order = ka.cmp(&kb);
    let (ca, cb) = (candidate(&a), candidate(&b));
    if ca != cb {
        assert_eq!(order, first(ca));
    } else if a.preferred != b.preferred {
        assert_eq!(order, first(a.preferred));
    } else if ha != hb {
        assert_eq!(order, first(ha > hb));
    } else if a.runs != b.runs {
        assert_eq!(order, first(a.runs < b.runs));
    } else {
        assert_eq!(order, first(!swap));
    }
}
