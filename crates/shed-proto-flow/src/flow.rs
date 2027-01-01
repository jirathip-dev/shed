//! The flow tables and their pure engine: each `flows/<flow>.md` becomes a module here with its `State`, `Fact`, `Action` and `row()`; a [`Tracker`] steps one subject through it, with time passed in as a number.

use std::collections::BTreeMap;
use std::fmt::Debug;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ErrorCode;

include!("../generated/flows.rs");

pub use link::State as Link;
pub use machine::State as Machine;
pub use terminal::State as Life;

/// The flows, as events and reports name them.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "schema",
    derive(JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum FlowName {
    /// A terminal name on one shed.
    Terminal,
    /// The held link to one machine.
    Link,
    /// A machine in the main host's list.
    Machine,
    /// This shed's own drain.
    Drain,
    /// One account of one provider.
    Account,
    /// One proxy key.
    Key,
}

/// One flow's generated table.
pub trait Table: 'static {
    /// Its states, the wire values.
    type State: Copy + Eq + Debug + Serialize + DeserializeOwned + 'static;
    /// Its facts.
    type Fact: Copy + Eq + Debug + 'static;
    /// Its actions.
    type Action: Copy + Eq + Debug + 'static;
    /// Its name.
    const NAME: FlowName;
    /// The state a new subject has.
    const START: Self::State;
    /// The fact the clock feeds when a row's time ran out.
    const GAVE_UP: Self::Fact;
    /// Every row, in file order.
    const ROWS: &'static [Row<Self>];
    /// Every fact, in file order.
    const FACTS: &'static [Self::Fact];
    /// The one row for this pair.
    fn row(state: Self::State, fact: Self::Fact) -> &'static Row<Self>;
}

/// One row: in its states, on its facts, go to `next`, do `act`, and set the clock.
#[derive(Debug)]
pub struct Row<T: Table + ?Sized> {
    /// Its id, as `T9`.
    pub id: &'static str,
    /// The state after it; `None` stays.
    pub next: Option<T::State>,
    /// What it does.
    pub act: Do<T::Action>,
    /// Who owes the next fact and by when; `None` leaves the clock as it was.
    pub clock: Option<Clock>,
}

/// What a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do<A> {
    /// Nothing.
    Nothing,
    /// Run this action.
    Act(A),
    /// Answer the call with this error.
    Refuse(ErrorCode),
    /// It cannot happen: logged `unexpected` if it does.
    Never,
}

/// Who owes the next fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// This server: it retries its action twice before it gives up.
    Shed,
    /// The program in the terminal.
    Program,
    /// Whoever uses shed.
    Caller,
}

/// A row's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// Who owes the next fact.
    pub owner: Owner,
    /// By when.
    pub within: Within,
    /// The `stuck` reason when the time runs out.
    pub or: &'static str,
}

/// When the next fact is owed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Within {
    /// Within this many seconds.
    Secs(u64),
    /// The action runs again every this many seconds, for as long as the state stays.
    Every(u64),
    /// Nothing is owed.
    Rest,
}

/// A subject's place in its flow, as every listing shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Flow<S> {
    /// Its state.
    pub state: S,
    /// When it entered `state`, unix seconds.
    pub since: u64,
    /// The row that put it there.
    pub row: String,
    /// Set while an escalation stands; cleared when the state moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<Stuck>,
}

/// An escalation that stands.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Stuck {
    /// The row's `or`.
    pub why: String,
    /// The row whose time ran out.
    pub row: String,
    /// When it gave up, unix seconds.
    pub since: u64,
}

/// Whether a flow's table only watches today's code or drives.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum Mode {
    /// Facts step the table, no action runs.
    Shadow,
    /// The table's actions run.
    Drive,
}

/// `flow.report` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ReportParams {
    /// Kept for older callers, unix seconds; default the last 7 days.
    #[cfg_attr(feature = "schema", serde(default))]
    pub since: Option<u64>,
    /// Ask this machine, over its held link.
    #[cfg_attr(feature = "schema", serde(default))]
    pub machine: Option<String>,
}

/// `flow.report` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Report {
    /// The build that answered.
    pub build: String,
    /// Echoed window start, unix seconds.
    pub since: u64,
    /// One entry a flow.
    pub flows: Vec<FlowReport>,
}

/// One flow in a [`Report`]: its counts since they were first kept.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct FlowReport {
    /// The flow.
    pub flow: FlowName,
    /// Shadow or drive.
    pub mode: Mode,
    /// The subjects it tracks now.
    pub subjects: u64,
    /// Row id to times it fired.
    pub fired: BTreeMap<String, u64>,
    /// Facts it never took, besides `gave_up`.
    pub never_seen: Vec<String>,
    /// `never` rows that fired, to times.
    pub unexpected: BTreeMap<String, u64>,
    /// `stuck` reasons, to times.
    pub stuck: BTreeMap<String, u64>,
}

/// What one fact or one clock did.
#[derive(Debug)]
pub struct Step<T: Table> {
    /// The row that fired.
    pub row: &'static Row<T>,
    /// The state before.
    pub from: T::State,
    /// The state after.
    pub to: T::State,
    /// The action for the runner to run.
    pub run: Option<T::Action>,
    /// The error for the handler to answer.
    pub refuse: Option<ErrorCode>,
    /// The `or` reason, on the step that gave up.
    pub stuck: Option<&'static str>,
    /// A `never` row fired.
    pub unexpected: bool,
}

struct Armed<T: Table> {
    row: &'static Row<T>,
    clock: Clock,
    due: u64,
    tries: u8,
}

/// One subject's place in its flow. Its fields are private: only `on` and `tick` move it.
pub struct Tracker<T: Table> {
    flow: Flow<T::State>,
    armed: Option<Armed<T>>,
}

impl<T: Table> Tracker<T> {
    /// A new subject, in the flow's start state.
    #[must_use]
    pub fn new(now: u64) -> Self {
        let flow = Flow {
            state: T::START,
            since: now,
            row: String::new(),
            stuck: None,
        };
        Self { flow, armed: None }
    }

    /// A subject from its saved record, its clock armed again from the row that put it there.
    #[must_use]
    pub fn resume(kept: &Flow<T::State>) -> Self {
        let mut tracker = Self {
            flow: kept.clone(),
            armed: None,
        };
        if kept.stuck.is_none()
            && let Some(row) = T::ROWS.iter().find(|r| r.id == kept.row)
        {
            tracker.arm(row, kept.since);
        }
        tracker
    }

    /// Its state.
    #[must_use]
    pub fn state(&self) -> T::State {
        self.flow.state
    }

    /// What a record saves and the wire shows.
    #[must_use]
    pub fn kept(&self) -> Flow<T::State> {
        self.flow.clone()
    }

    /// When `tick` next has something to say. A deadline past `u64::MAX` saturates there, so an `every` row armed that late runs on each `tick` at `u64::MAX`.
    #[must_use]
    pub fn due(&self) -> Option<u64> {
        self.armed.as_ref().map(|a| a.due)
    }

    /// Take one fact at `now`.
    pub fn on(&mut self, fact: T::Fact, now: u64) -> Step<T> {
        let row = T::row(self.flow.state, fact);
        let from = self.flow.state;
        let to = row.next.unwrap_or(from);
        if to != from {
            self.flow = Flow {
                state: to,
                since: now,
                row: row.id.to_owned(),
                stuck: None,
            };
        }
        self.arm(row, now);
        step(row, from, to)
    }

    /// The clock at `now`: a retry, an `every` run, or `stuck` and the `gave_up` row.
    pub fn tick(&mut self, now: u64) -> Option<Step<T>> {
        let armed = self.armed.as_mut().filter(|a| a.due <= now)?;
        let (row, state) = (armed.row, self.flow.state);
        let retry = armed.clock.owner == Owner::Shed && matches!(row.act, Do::Act(_));
        match armed.clock.within {
            Within::Every(secs) => armed.due = now.saturating_add(secs),
            Within::Secs(secs) if retry && armed.tries < 2 => {
                armed.tries += 1;
                armed.due = now.saturating_add(secs);
            }
            _ => {
                let why = armed.clock.or;
                self.armed = None;
                let stuck = Stuck {
                    why: why.to_owned(),
                    row: row.id.to_owned(),
                    since: now,
                };
                self.flow.stuck = Some(stuck);
                let mut gave_up = self.on(T::GAVE_UP, now);
                gave_up.stuck = Some(why);
                return Some(gave_up);
            }
        }
        Some(step(row, state, state))
    }

    fn arm(&mut self, row: &'static Row<T>, now: u64) {
        let Some(clock) = row.clock else { return };
        self.armed = match clock.within {
            Within::Secs(secs) | Within::Every(secs) => Some(Armed {
                row,
                clock,
                due: now.saturating_add(secs),
                tries: 0,
            }),
            Within::Rest => None,
        };
    }
}

fn step<T: Table>(row: &'static Row<T>, from: T::State, to: T::State) -> Step<T> {
    let act = row.act;
    Step {
        row,
        from,
        to,
        run: if let Do::Act(a) = act { Some(a) } else { None },
        refuse: if let Do::Refuse(e) = act {
            Some(e)
        } else {
            None
        },
        stuck: None,
        unexpected: act == Do::Never,
    }
}

shed_record::tables!("flow");

#[cfg(kani)]
mod laws {
    use super::*;

    fn next_of<T: Table>(state: T::State, fact: T::Fact) -> (T::State, &'static Row<T>) {
        let row = T::row(state, fact);
        (row.next.unwrap_or(state), row)
    }

    #[kani::proof]
    fn terminal_flow_safety_and_authority() {
        use terminal::{Action, Fact, State, Terminal as T};
        let states = [
            State::Free,
            State::Starting,
            State::Running,
            State::Asleep,
            State::Done,
            State::Exited,
            State::Gone,
        ];
        let s = states[kani::any_where(|i: &usize| *i < states.len())];
        let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
        let (to, row) = next_of::<T>(s, f);
        let live = matches!(
            s,
            State::Starting | State::Running | State::Asleep | State::Done
        );
        let gone = matches!(s, State::Exited | State::Gone);
        if let Do::Act(a) = row.act {
            let allowed = match a {
                Action::Start => s == State::Free && matches!(f, Fact::Run | Fact::Replace),
                Action::Restart => gone && f == Fact::Replace,
                Action::EndTree => live && matches!(f, Fact::Exit | Fact::Lost | Fact::Kill),
                Action::Wake => s == State::Asleep && f == Fact::Input,
                Action::Pass => live && s != State::Asleep && f == Fact::Input,
                Action::Clear => {
                    (gone && f == Fact::Rm) || (s == State::Gone && f == Fact::Expired)
                }
            };
            assert!(allowed);
        }
        match s {
            State::Free => match f {
                Fact::Run | Fact::Replace => {
                    assert!(to == State::Starting && row.act == Do::Act(Action::Start));
                    assert!(matches!(row.clock.map(|c| c.within), Some(Within::Secs(_))));
                }
                Fact::Input | Fact::Kill | Fact::Rm => {
                    assert!(to == s && row.act == Do::Refuse(ErrorCode::NoSuchTerminal));
                }
                _ => assert!(to == s && row.act == Do::Never),
            },
            _ if live => {
                assert!(to != State::Free && to != State::Gone);
                match f {
                    Fact::Run | Fact::Replace => {
                        assert!(to == s && row.act == Do::Refuse(ErrorCode::NameTaken));
                    }
                    Fact::Rm => {
                        assert!(to == s && row.act == Do::Refuse(ErrorCode::StillRunning));
                    }
                    Fact::Exit | Fact::Lost => {
                        assert!(to == State::Exited && row.act == Do::Act(Action::EndTree));
                        assert!(matches!(row.clock.map(|c| c.within), Some(Within::Secs(_))));
                    }
                    Fact::Kill => {
                        assert!(to == s && row.act == Do::Act(Action::EndTree));
                    }
                    Fact::Empty | Fact::Expired => assert!(to == s && row.act == Do::Never),
                    Fact::Input => match s {
                        State::Asleep => {
                            assert!(to == State::Starting && row.act == Do::Act(Action::Wake));
                        }
                        State::Done => {
                            assert!(to == State::Running && row.act == Do::Act(Action::Pass));
                        }
                        _ => assert!(to == s && row.act == Do::Act(Action::Pass)),
                    },
                    Fact::Ready | Fact::Working | Fact::Done | Fact::Slept | Fact::GaveUp => {
                        assert!(matches!(row.act, Do::Nothing | Do::Never));
                    }
                }
            }
            State::Exited | State::Gone => match f {
                Fact::Input => {
                    assert!(to == s && row.act == Do::Refuse(ErrorCode::NoSuchTerminal));
                }
                Fact::Run => assert!(to == s && row.act == Do::Refuse(ErrorCode::NameTaken)),
                Fact::Replace => {
                    assert!(to == State::Starting && row.act == Do::Act(Action::Restart));
                }
                Fact::Rm => assert!(to == State::Free && row.act == Do::Act(Action::Clear)),
                Fact::Exit | Fact::Lost => assert!(to == s && row.act == Do::Never),
                Fact::Empty if s == State::Exited => {
                    assert!(to == State::Gone && row.act == Do::Nothing);
                }
                Fact::Expired if s == State::Gone => {
                    assert!(to == State::Free && row.act == Do::Act(Action::Clear));
                }
                _ => assert!(to == s && matches!(row.act, Do::Nothing | Do::Never)),
            },
            _ => unreachable!(),
        }
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn key_flow_non_resurrection_and_unknown_safety() {
        use key::{Action, Fact, Key as T, State};
        let states = [State::Issued, State::InUse, State::Ended];
        let s = states[kani::any_where(|i: &usize| *i < states.len())];
        let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
        let (to, row) = next_of::<T>(s, f);
        match s {
            State::Issued => match f {
                Fact::Started | Fact::Alive => assert!(to == State::InUse),
                Fact::Refused | Fact::Gone | Fact::Revoke => assert!(to == State::Ended),
                Fact::Unknown => {
                    assert!(to == State::Issued && row.act == Do::Act(Action::Find));
                }
                Fact::GaveUp => assert!(to == State::Issued),
            },
            State::InUse => match f {
                Fact::Gone | Fact::Revoke => assert!(to == State::Ended),
                Fact::Started | Fact::Alive | Fact::Unknown => {
                    assert!(to == State::InUse && row.act == Do::Nothing);
                }
                Fact::Refused | Fact::GaveUp => {
                    assert!(to == State::InUse && row.act == Do::Never);
                }
            },
            State::Ended => {
                assert!(to == State::Ended && matches!(row.act, Do::Nothing | Do::Never));
            }
        }
        let mut cur = State::Ended;
        for _ in 0..4 {
            let step_fact = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
            let (next, r) = next_of::<T>(cur, step_fact);
            assert!(next == State::Ended && matches!(r.act, Do::Nothing | Do::Never));
            cur = next;
        }
    }

    #[kani::proof]
    fn link_flow_recovery_and_dialing() {
        use link::{Action, Fact, Link as T, State};
        let states = [
            State::Down,
            State::Reconnecting,
            State::Up,
            State::Slow,
            State::Hung,
        ];
        let s = states[kani::any_where(|i: &usize| *i < states.len())];
        let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
        let (to, row) = next_of::<T>(s, f);
        match s {
            State::Down => match f {
                Fact::Dialed => assert!(to == State::Up && row.act == Do::Act(Action::Learn)),
                Fact::DialFailed | Fact::Refused => {
                    assert!(to == State::Down && row.act == Do::Act(Action::Dial));
                    assert!(matches!(
                        row.clock.map(|c| c.within),
                        Some(Within::Every(60))
                    ));
                }
                _ => assert!(to == State::Down && row.act == Do::Never),
            },
            State::Reconnecting => match f {
                Fact::Dialed => assert!(to == State::Up && row.act == Do::Act(Action::Learn)),
                Fact::Refused | Fact::GaveUp => {
                    assert!(to == State::Down && row.act == Do::Act(Action::Dial));
                    assert!(matches!(
                        row.clock.map(|c| c.within),
                        Some(Within::Every(60))
                    ));
                }
                _ => assert!(to == State::Reconnecting && row.act == Do::Nothing),
            },
            State::Up | State::Slow => match f {
                Fact::Silent => {
                    assert!(to == State::Hung && row.act == Do::Act(Action::Cut));
                    assert!(matches!(row.clock.map(|c| c.within), Some(Within::Secs(_))));
                }
                Fact::Closed => {
                    assert!(to == State::Reconnecting && row.act == Do::Act(Action::Dial));
                    assert!(matches!(row.clock.map(|c| c.within), Some(Within::Secs(_))));
                }
                Fact::CallLate => assert!(to == State::Slow && row.act == Do::Act(Action::Fresh)),
                Fact::Late if s == State::Up => assert!(to == State::Slow),
                Fact::Steady if s == State::Slow => assert!(to == State::Up),
                Fact::Dialed | Fact::DialFailed | Fact::Refused | Fact::GaveUp => {
                    assert!(to == s && row.act == Do::Never);
                }
                _ => assert!(to == s && row.act == Do::Nothing),
            },
            State::Hung => match f {
                Fact::Closed | Fact::GaveUp => {
                    assert!(to == State::Reconnecting && row.act == Do::Act(Action::Dial));
                    assert!(matches!(row.clock.map(|c| c.within), Some(Within::Secs(_))));
                }
                Fact::Dialed | Fact::DialFailed | Fact::Refused => {
                    assert!(to == State::Hung && row.act == Do::Never);
                }
                _ => assert!(to == State::Hung && row.act == Do::Nothing),
            },
        }
    }

    #[kani::proof]
    fn machine_flow_key_hold_and_removal() {
        use machine::{Action, Fact, Machine as T, State};
        let states = [
            State::Removed,
            State::Added,
            State::Up,
            State::Offline,
            State::Draining,
            State::KeyChanged,
        ];
        let s = states[kani::any_where(|i: &usize| *i < states.len())];
        let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
        let (to, row) = next_of::<T>(s, f);
        match s {
            State::Removed => match f {
                Fact::Add | Fact::Change | Fact::Listed => {
                    assert!(to == State::Added && row.act == Do::Act(Action::Link));
                }
                Fact::Rm | Fact::Unlisted => {
                    assert!(to == State::Removed && row.act == Do::Nothing)
                }
                _ => assert!(to == State::Removed && row.act == Do::Never),
            },
            State::KeyChanged => match f {
                Fact::Change => assert!(to == State::Added && row.act == Do::Act(Action::Relink)),
                Fact::Rm | Fact::Unlisted => {
                    assert!(to == State::Removed && row.act == Do::Act(Action::Unlink));
                }
                Fact::GaveUp => assert!(to == State::KeyChanged && row.act == Do::Never),
                _ => assert!(to == State::KeyChanged && row.act == Do::Nothing),
            },
            _ => match f {
                Fact::Rm | Fact::Unlisted => {
                    assert!(to == State::Removed && row.act == Do::Act(Action::Unlink));
                }
                Fact::Change => assert!(to == State::Added && row.act == Do::Act(Action::Relink)),
                Fact::KeyMismatch => {
                    assert!(to == State::KeyChanged && row.act == Do::Act(Action::Hold));
                }
                Fact::Add | Fact::Listed => assert!(to == s && row.act == Do::Nothing),
                Fact::LinkDown if matches!(s, State::Added | State::Up | State::Draining) => {
                    assert!(to == State::Offline);
                }
                Fact::LinkUp if matches!(s, State::Added | State::Offline) => {
                    assert!(to == State::Up);
                }
                Fact::Draining if s == State::Up => assert!(to == State::Draining),
                Fact::Serving if s == State::Draining => assert!(to == State::Up),
                _ => {}
            },
        }
    }

    #[kani::proof]
    fn account_flow_limit_and_signout() {
        use account::{Account as T, Action, Fact, State};
        let states = [
            State::SignedOut,
            State::SignedIn,
            State::AtLimit,
            State::Switched,
        ];
        let s = states[kani::any_where(|i: &usize| *i < states.len())];
        let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
        let (to, row) = next_of::<T>(s, f);
        let switch = s == State::SignedIn && f == Fact::Limited;
        assert_eq!(row.act == Do::Act(Action::Switch), switch);
        assert!(switch || matches!(row.act, Do::Nothing | Do::Never));
        match s {
            State::SignedOut => match f {
                Fact::In => assert!(to == State::SignedIn && row.act == Do::Nothing),
                Fact::GaveUp => assert!(to == State::SignedOut && row.act == Do::Never),
                _ => assert!(to == State::SignedOut && row.act == Do::Nothing),
            },
            _ if f == Fact::Out => {
                assert!(to == State::SignedOut && row.act == Do::Nothing);
                assert!(matches!(row.clock.map(|c| c.within), Some(Within::Rest)));
            }
            State::SignedIn => match f {
                Fact::Limited => {
                    assert!(to == State::AtLimit && row.act == Do::Act(Action::Switch));
                    assert!(matches!(row.clock.map(|c| c.within), Some(Within::Secs(_))));
                }
                Fact::GaveUp => assert!(to == State::SignedIn && row.act == Do::Never),
                _ => assert!(to == State::SignedIn && row.act == Do::Nothing),
            },
            State::AtLimit => match f {
                Fact::Moved => assert!(to == State::Switched && row.act == Do::Nothing),
                Fact::Reset => assert!(to == State::SignedIn && row.act == Do::Nothing),
                Fact::GaveUp => {
                    assert!(to == State::AtLimit && row.act == Do::Nothing);
                    assert!(matches!(row.clock.map(|c| c.within), Some(Within::Rest)));
                }
                _ => assert!(to == State::AtLimit && row.act == Do::Nothing),
            },
            State::Switched => match f {
                Fact::Reset => assert!(to == State::SignedIn && row.act == Do::Nothing),
                Fact::GaveUp => assert!(to == State::Switched && row.act == Do::Never),
                _ => assert!(to == State::Switched && row.act == Do::Nothing),
            },
        }
    }

    #[kani::proof]
    fn drain_flow_idempotency_and_rest() {
        use drain::{Action, Drain as T, Fact, State};
        let states = [State::Serving, State::Draining];
        let s = states[kani::any_where(|i: &usize| *i < states.len())];
        let f = T::FACTS[kani::any_where(|i: &usize| *i < T::FACTS.len())];
        let (to, row) = next_of::<T>(s, f);
        match (s, f) {
            (State::Serving, Fact::Drain) => {
                assert!(to == State::Draining && row.act == Do::Act(Action::EndSpares));
                assert!(matches!(row.clock.map(|c| c.within), Some(Within::Rest)));
            }
            (State::Draining, Fact::Lift) => {
                assert!(to == State::Serving && row.act == Do::Nothing);
                assert!(matches!(row.clock.map(|c| c.within), Some(Within::Rest)));
            }
            (State::Serving, Fact::Lift) | (State::Draining, Fact::Drain) => {
                assert!(to == s && row.act == Do::Nothing);
            }
            (_, Fact::GaveUp) => assert!(to == s && row.act == Do::Never),
        }
    }
}
