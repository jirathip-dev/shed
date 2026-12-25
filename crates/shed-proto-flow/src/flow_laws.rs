use crate::flow::{Do, Flow, Owner, Step, Stuck, Table, Tracker, Within};

fn later(than: u64) -> u64 {
    kani::any_where(|t: &u64| *t >= than)
}

fn waiting<T: Table>(state: T::State, since: u64) -> Tracker<T> {
    let kept = Flow {
        state,
        since,
        row: String::new(),
        stuck: Some(Stuck {
            why: String::new(),
            row: String::new(),
            since,
        }),
    };
    let tracker = Tracker::resume(&kept);
    core::mem::forget(kept);
    assert!(tracker.state() == state && tracker.due().is_none());
    tracker
}

fn same_place<T: Table>(step: &Step<T>, state: T::State) {
    assert!(step.from == state && step.to == state);
    assert!(step.stuck.is_none());
}

fn pick<T: Table>(states: &[T::State]) -> (T::State, T::Fact) {
    let s = states[kani::any_where(|i: &usize| *i < states.len())];
    let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
    (s, f)
}

fn clock_law<T: Table>(states: &[T::State]) {
    let (s, f) = pick::<T>(states);
    let mut tracker = waiting::<T>(s, 0);
    let row = T::row(s, f);
    let to = row.next.unwrap_or(s);
    let now: u64 = kani::any();
    let step = tracker.on(f, now);
    assert!(core::ptr::eq(step.row, row) && step.from == s && step.to == to);
    assert!(tracker.state() == to);
    let Some((clock, secs)) = row.clock.and_then(|c| match c.within {
        Within::Rest => None,
        Within::Secs(n) | Within::Every(n) => Some((c, n)),
    }) else {
        assert!(tracker.due().is_none());
        assert!(tracker.tick(kani::any()).is_none());
        return;
    };
    let mut due = now.saturating_add(secs);
    assert!(tracker.due() == Some(due));
    if due > 0 {
        let early = kani::any_where(|t: &u64| *t < due);
        assert!(tracker.tick(early).is_none() && tracker.due() == Some(due));
    }
    let every = matches!(clock.within, Within::Every(_));
    let retry = clock.owner == Owner::Shed && matches!(row.act, Do::Act(_));
    for _ in 0..if every || retry { 2 } else { 0 } {
        let at = later(due);
        let beat = tracker.tick(at);
        assert!(beat.is_some());
        if let Some(beat) = beat {
            assert!(core::ptr::eq(beat.row, row));
            same_place(&beat, to);
        }
        let next = at.saturating_add(secs);
        assert!(tracker.due() == Some(next) && next >= due);
        due = next;
    }
    if every {
        let kept = tracker.kept();
        assert!(kept.stuck.is_some() == (to == s));
        core::mem::forget((tracker, kept));
        return;
    }
    let at = later(due);
    let gave = tracker.tick(at);
    let up = T::row(to, T::GAVE_UP);
    let after = up.next.unwrap_or(to);
    assert!(gave.is_some());
    if let Some(gave) = gave {
        assert!(core::ptr::eq(gave.row, up) && gave.from == to && gave.to == after);
        assert!(gave.stuck.is_some_and(|why| core::ptr::eq(why, clock.or)));
    }
    assert!(tracker.state() == after);
    let kept = tracker.kept();
    assert!(kept.stuck.is_some() == (after == to));
    assert!(kept.stuck.as_ref().is_none_or(|stuck| stuck.since == at));
    core::mem::forget((tracker, kept));
}

fn stuck_law<T: Table>(states: &[T::State]) {
    let (s, f) = pick::<T>(states);
    let (since, now): (u64, u64) = (kani::any(), kani::any());
    let mut tracker = waiting::<T>(s, since);
    let row = T::row(s, f);
    tracker.on(f, now);
    let flow = tracker.kept();
    if row.next.is_none_or(|to| to == s) {
        assert!(flow.since == since && flow.row.is_empty() && flow.stuck.is_some());
    } else {
        assert!(flow.since == now && flow.row.len() == row.id.len() && flow.stuck.is_none());
    }
    core::mem::forget((tracker, flow));
}

macro_rules! laws {
    ($($flow:ident $table:ident: $($state:ident)*;)*) => {$(
        mod $flow {
            use crate::flow::$flow::{State, $table};

            const STATES: &[State] = &[$(State::$state),*];

            #[kani::proof]
            #[kani::unwind(4)]
            fn clock() {
                super::clock_law::<$table>(STATES);
            }

            #[kani::proof]
            #[kani::unwind(4)]
            fn stuck() {
                super::stuck_law::<$table>(STATES);
            }
        }
    )*};
}

laws! {
    terminal Terminal: Free Starting Running Asleep Done Exited Gone;
    link Link: Down Reconnecting Up Slow Hung;
    machine Machine: Removed Added Up Offline Draining KeyChanged;
    drain Drain: Serving Draining;
    account Account: SignedOut SignedIn AtLimit Switched;
    key Key: Issued InUse Ended;
}
