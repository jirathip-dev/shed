use std::collections::BTreeMap;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::Index;
use shed_proto::{Provider, Tokens};

use super::tests::{Temp, add, provider, remove, temp};
use super::{Began, Check, Fact, Reading, Said, Store, Unauthed};
use crate::token::Token;

const NAMES: [&str; 2] = ["a", "b"];
const DAYS: [&str; 2] = ["2026-12-01", "2026-12-02"];
const ENDS: [&str; 2] = ["2027-01-01", "2027-02-01"];

#[derive(Debug, Clone)]
enum Op {
    Wait(u64),
    Begin(usize, bool),
    Finish(Index),
    Limit(usize, u64),
    Unauthed(usize),
    Prefer(Option<usize>),
    Ends(usize, Option<usize>),
    Refuse(usize),
    Spend(usize, usize, u64),
    Replace(usize),
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let one = 0..NAMES.len();
    vec(
        prop_oneof![
            3 => (0_u64..90).prop_map(Op::Wait),
            4 => (one.clone(), any::<bool>()).prop_map(|(n, signed_in)| Op::Begin(n, signed_in)),
            4 => any::<Index>().prop_map(Op::Finish),
            1 => (one.clone(), 1_u64..9_000).prop_map(|(n, secs)| Op::Limit(n, secs)),
            2 => one.clone().prop_map(Op::Unauthed),
            1 => proptest::option::of(one.clone()).prop_map(Op::Prefer),
            1 => (one.clone(), proptest::option::of(0..ENDS.len())).prop_map(|(n, on)| Op::Ends(n, on)),
            1 => one.clone().prop_map(Op::Refuse),
            1 => (one.clone(), 0..DAYS.len(), 1_u64..9).prop_map(|(n, day, t)| Op::Spend(n, day, t)),
            1 => one.prop_map(Op::Replace),
        ],
        1..16,
    )
}

#[derive(Default)]
struct Facts {
    made: usize,
    done: usize,
    limited_until: Option<u64>,
    preferred: bool,
    ends: Option<&'static str>,
    refused: bool,
    spent: BTreeMap<&'static str, u64>,
}

struct Slow {
    name: usize,
    made: usize,
    turn: usize,
    signed_in: bool,
    began: Began,
}

struct World {
    _dir: Temp,
    store: Store,
    provider: Provider,
    now: u64,
    turns: usize,
    facts: [Facts; NAMES.len()],
    slow: Vec<Slow>,
}

fn world(tag: &str) -> World {
    let dir = temp(tag);
    let store = Store::beside(&dir.path().join("state.json"));
    let provider = provider();
    for name in NAMES {
        store.add(&provider, &add(name, None)).expect("added");
    }
    World {
        _dir: dir,
        store,
        provider,
        now: 1_000,
        turns: 0,
        facts: <[Facts; NAMES.len()]>::default(),
        slow: Vec::new(),
    }
}

fn works(reading: &Reading, mark: &Unauthed) -> bool {
    reading.signed_in && reading.checked_at.is_some_and(|t| t > mark.at)
}

impl World {
    fn read(&self, name: usize) -> Reading {
        self.store.reading(&self.provider, NAMES[name])
    }

    fn began(&mut self, name: usize) -> (usize, Began) {
        self.turns += 1;
        let began = self.store.began(&self.provider, NAMES[name]);
        let mut began = began.expect("began");
        began.at = self.now;
        (self.turns, began)
    }

    fn begin(&mut self, name: usize, signed_in: bool) {
        let (turn, began) = self.began(name);
        self.slow.push(Slow {
            name,
            made: self.facts[name].made,
            turn,
            signed_in,
            began,
        });
    }

    fn finish(&mut self, slow: &Slow) -> Result<(), TestCaseError> {
        let was = self.read(slow.name);
        let at = slow.began.at;
        let said = Said {
            signed_in: slow.signed_in,
            ..Said::default()
        };
        let check = Fact::Checked(Check {
            began: at,
            saw: slow.began.saw,
            status: Some(Ok(said)),
            ..Check::default()
        });
        self.store
            .land(&self.provider, NAMES[slow.name], &slow.began, check)
            .expect("checked");
        let now = self.read(slow.name);
        let facts = &mut self.facts[slow.name];
        if slow.made != facts.made || slow.turn < facts.done {
            let json = |r: &Reading| serde_json::to_value(r).expect("json");
            prop_assert_eq!(json(&now), json(&was), "a late check changed it");
            return Ok(());
        }
        facts.done = slow.turn;
        prop_assert!(now.checked_at >= was.checked_at, "an older check won");
        prop_assert_eq!((now.checked_at, now.signed_in), (Some(at), slow.signed_in));
        match (&was.unauthed, &now.unauthed) {
            (Some(mark), None) => prop_assert!(works(&was, mark) || works(&now, mark)),
            (Some(mark), Some(kept)) => {
                prop_assert_eq!((&kept.session, kept.at), (&mark.session, mark.at));
                prop_assert!(!(works(&was, mark) || works(&now, mark)));
                prop_assert_eq!(kept.tries, mark.tries + u32::from(at >= mark.at));
            }
            (None, mark) => prop_assert!(mark.is_none(), "a check made a mark"),
        }
        Ok(())
    }

    fn step(&mut self, op: &Op) -> Result<(), TestCaseError> {
        let (store, p) = (&self.store, &self.provider);
        let id = |name: usize| self.read(name).id;
        match *op {
            Op::Wait(secs) => self.now += secs,
            Op::Begin(name, signed_in) => self.begin(name, signed_in),
            Op::Finish(at) if !self.slow.is_empty() => {
                let slow = self.slow.remove(at.index(self.slow.len()));
                self.finish(&slow)?;
            }
            Op::Finish(_) => {}
            Op::Limit(name, secs) => {
                let until = self.now + secs;
                let (turn, began) = self.began(name);
                let limit = Fact::Limited {
                    at: self.now,
                    until,
                    guess: false,
                    note: None,
                    usage: None,
                };
                (self.store.land(&self.provider, NAMES[name], &began, limit)).expect("limited");
                self.facts[name].limited_until = Some(until);
                self.facts[name].done = turn;
            }
            Op::Unauthed(name) => {
                let session = format!("s{}", self.now);
                store
                    .unauthed(p, NAMES[name], id(name).as_deref(), &session, self.now)
                    .expect("marked");
                let mark = self.read(name).unauthed;
                prop_assert_eq!(mark.map(|m| (m.session, m.at)), Some((session, self.now)));
            }
            Op::Prefer(name) => {
                store.prefer(p, name.map(|n| NAMES[n])).expect("preferred");
                for (n, facts) in self.facts.iter_mut().enumerate() {
                    facts.preferred = name == Some(n);
                }
            }
            Op::Ends(name, on) => {
                let on = on.map(|at| ENDS[at]);
                store.set_ends(p, NAMES[name], on).expect("set");
                self.facts[name].ends = on;
            }
            Op::Refuse(name) => {
                let (id, token) = (id(name), Token::from_raw("t".into()));
                if !store.token_file(p, NAMES[name]).exists() {
                    let saved = store.save_token(p, NAMES[name], id.as_deref(), &token);
                    saved.expect("token");
                }
                let fresh = store.reject(p, NAMES[name], id.as_deref(), &token);
                let fresh = fresh.expect("refused");
                prop_assert_eq!(fresh, !self.facts[name].refused, "told once");
                self.facts[name].refused = true;
            }
            Op::Spend(name, day, input) => {
                let tokens = Tokens {
                    input,
                    ..Tokens::default()
                };
                store
                    .spent(
                        p,
                        NAMES[name],
                        id(name).as_deref(),
                        ("x-acp", DAYS[day]),
                        tokens,
                        None,
                    )
                    .expect("spent");
                *self.facts[name].spent.entry(DAYS[day]).or_default() += input;
            }
            Op::Replace(name) => {
                remove(store, p, NAMES[name]).expect("removed");
                store.add(p, &add(NAMES[name], None)).expect("added");
                self.facts[name] = Facts {
                    made: self.facts[name].made + 1,
                    ..Facts::default()
                };
            }
        }
        Ok(())
    }

    fn holds(&self) -> Result<(), TestCaseError> {
        for (name, facts) in self.facts.iter().enumerate() {
            let read = self.read(name);
            prop_assert_eq!(read.limited_until, facts.limited_until);
            prop_assert_eq!(read.preferred, facts.preferred);
            prop_assert_eq!(read.ends.as_ref().map(|e| e.on.as_str()), facts.ends);
            prop_assert_eq!(read.rejected.is_some(), facts.refused);
            let spent: BTreeMap<&str, u64> = (read.daily.iter())
                .map(|(day, by)| (day.as_str(), by.values().map(|u| u.tokens.input).sum()))
                .collect();
            prop_assert_eq!(&spent, &facts.spent);
        }
        Ok(())
    }
}

proptest! {
    #[test]
    fn prop_no_order_of_slow_checks_undoes_what_another_writer_said(ops in ops()) {
        let mut world = world("store-props");
        for op in ops {
            world.step(&op)?;
            world.holds()?;
        }
    }
}
