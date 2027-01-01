use super::Lane;
use super::account::Switch;
use shed_core::clock::tokio_now;
use shed_proto::SteerOutcome;
use std::time::Duration;

const CANCEL_WITHIN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Course {
    pub(super) turns: usize,
    pub(super) restart: bool,
    pub(super) cancel: bool,
    pub(super) moves: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fact {
    Prompted,
    TurnOver,
    Failed,
    CancelAsked,
    Cancelled { again: bool },
    Stopped,
    Restarts,
    Relaunched,
    Moves { carries: bool },
    Moved,
    Stayed,
    Unsaid,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Sent,
    Later,
    Carried,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Next {
    Waits(Place),
    Told(SteerOutcome),
}

impl Course {
    pub(super) fn after(self, fact: Fact) -> Self {
        let mut next = self;
        match fact {
            Fact::Prompted => next.turns = self.turns.saturating_add(1),
            Fact::TurnOver => next.turns = self.turns.saturating_sub(1),
            Fact::Failed | Fact::Stopped => next.turns = 0,
            Fact::CancelAsked => next.cancel = true,
            Fact::Cancelled { again } => (next.turns, next.restart) = (0, self.restart || again),
            Fact::Restarts => next.restart = true,
            Fact::Relaunched => next.restart = false,
            Fact::Moves { .. } => next.moves = true,
            Fact::Moved | Fact::Stayed => next.moves = false,
            Fact::Unsaid | Fact::Ended => {}
        }
        next.cancel &= next.turns > 0;
        next
    }

    pub(super) const fn free(self) -> bool {
        !(self.cancel || self.restart || self.moves)
    }

    pub(super) const fn steers(self) -> Place {
        if self.turns == 0 || self.restart || self.moves {
            Place::Later
        } else {
            Place::Sent
        }
    }
}

impl Place {
    pub(super) fn after(self, next: Course, fact: Fact) -> Next {
        let agent_goes_on = next.turns > 0 || next.restart || next.moves;
        match (self, fact) {
            (_, Fact::Ended)
            | (Self::Sent, Fact::Failed | Fact::Unsaid)
            | (Self::Carried, Fact::Stayed) => Next::Told(SteerOutcome::Failed),
            (Self::Sent, _) if !agent_goes_on => Next::Told(SteerOutcome::Failed),
            (Self::Later, Fact::Moves { carries: true }) => Next::Waits(Self::Carried),
            (Self::Carried, Fact::Moved) => Next::Waits(Self::Later),
            (place, _) => Next::Waits(place),
        }
    }
}

impl Lane {
    fn course(&self) -> Course {
        Course {
            turns: self.turns,
            restart: self.restart,
            cancel: self.cancel_by.is_some(),
            moves: self.switch.is_some(),
        }
    }

    pub(super) fn free(&self) -> bool {
        self.course().free() && !self.way.holds()
    }

    pub(super) fn steers_to(&self) -> Place {
        if self.way.holds() {
            Place::Later
        } else {
            self.course().steers()
        }
    }

    pub(super) fn step(&mut self, fact: Fact, why: &str) {
        let next = self.course().after(fact);
        (self.turns, self.restart) = (next.turns, next.restart);
        let by = self
            .cancel_by
            .unwrap_or_else(|| tokio_now() + CANCEL_WITHIN);
        self.cancel_by = next.cancel.then_some(by);
        self.switch = self.switch.take().filter(|_| next.moves);
        for (message, outcome) in self.steers.step(next, fact) {
            self.tell(&message, outcome, Some(why.to_owned()));
        }
    }

    pub(super) fn moves(&mut self, to: Switch, carries: bool) {
        self.switch = Some(to);
        self.step(Fact::Moves { carries }, "");
    }
}

#[cfg(kani)]
mod laws {
    use super::*;

    impl kani::Arbitrary for Fact {
        fn any() -> Self {
            match kani::any::<u8>() {
                0 => Self::Prompted,
                1 => Self::TurnOver,
                2 => Self::Failed,
                3 => Self::CancelAsked,
                4 => Self::Cancelled { again: kani::any() },
                5 => Self::Stopped,
                6 => Self::Restarts,
                7 => Self::Relaunched,
                8 => Self::Moves {
                    carries: kani::any(),
                },
                9 => Self::Moved,
                10 => Self::Stayed,
                11 => Self::Unsaid,
                _ => Self::Ended,
            }
        }
    }

    fn holds(course: Course, place: Place) -> bool {
        let agent_goes_on = course.turns > 0 || course.restart || course.moves;
        let freed = match place {
            Place::Sent => agent_goes_on,
            Place::Later => true,
            Place::Carried => course.moves,
        };
        freed && (!course.cancel || course.turns > 0)
    }

    fn any_message() -> (Course, Place) {
        let course = Course {
            turns: kani::any(),
            restart: kani::any(),
            cancel: kani::any(),
            moves: kani::any(),
        };
        let place = match kani::any::<u8>() {
            0 => Place::Sent,
            1 => Place::Later,
            _ => Place::Carried,
        };
        kani::assume(holds(course, place));
        (course, place)
    }

    #[kani::proof]
    fn a_message_waits_where_something_ends_its_wait_or_its_client_is_told() {
        let (course, place) = any_message();
        let fact: Fact = kani::any();
        let next = course.after(fact);
        match place.after(next, fact) {
            Next::Waits(waits) => {
                assert!(holds(next, waits));
                assert!(fact != Fact::Ended);
                let moved = place == Place::Later && matches!(fact, Fact::Moves { carries: true });
                let back = place == Place::Carried && fact == Fact::Moved;
                assert!(waits == place || moved || back);
            }
            Next::Told(outcome) => assert!(outcome == SteerOutcome::Failed),
        }
    }

    #[kani::proof]
    fn a_waiting_message_is_failed_only_by_the_end_or_by_a_failed_move_that_carried_it() {
        let (course, place) = any_message();
        kani::assume(place != Place::Sent);
        let fact: Fact = kani::any();
        if let Next::Told(_) = place.after(course.after(fact), fact) {
            let carried = place == Place::Carried && fact == Fact::Stayed;
            assert!(fact == Fact::Ended || carried);
        }
    }

    #[kani::proof]
    fn a_message_goes_into_a_turn_only_while_one_runs_and_starts_one_only_on_a_free_lane() {
        let (course, _) = any_message();
        if course.steers() == Place::Sent {
            assert!(course.turns > 0 && holds(course, Place::Sent));
        }
        if course.free() {
            let next = course.after(Fact::Prompted);
            assert!(next.turns > 0 && next.free());
        }
    }
}
