use std::collections::BTreeMap;

use proptest::collection::{btree_map, vec};
use proptest::prelude::*;

use super::*;

#[derive(Clone, Debug)]
enum Op {
    Join(String),
    Leave(prop::sample::Index),
    Limit(u32, BTreeMap<String, u32>),
}

fn limits() -> impl Strategy<Value = (u32, BTreeMap<String, u32>)> {
    (0_u32..6, btree_map("[a-c]", 0_u32..4, 0..3))
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let op = prop_oneof![
        5 => "[a-d]".prop_map(Op::Join),
        3 => any::<prop::sample::Index>().prop_map(Op::Leave),
        1 => limits().prop_map(|(max, kinds)| Op::Limit(max, kinds)),
    ];
    vec(op, 0..60)
}

fn of(max: u32, kinds: BTreeMap<String, u32>) -> SlotLimits {
    SlotLimits {
        max,
        kinds,
        ..SlotLimits::default()
    }
}

fn admitted(line: &Line, was: &BTreeMap<u64, u64>, now: u64) -> Result<(), TestCaseError> {
    let held = |kind: Option<&str>| {
        let runs = line.tickets.iter().map(|(_, t)| t).filter(|t| t.running);
        let runs = runs.filter(|t| kind.is_none_or(|k| t.kind == k));
        u32::try_from(runs.count()).unwrap()
    };
    let mut waits = Vec::new();
    for (id, t) in &line.tickets {
        let cap = line.limits.kinds.get(&t.kind).copied();
        let kind = held(Some(&t.kind));
        if let Some(since) = was.get(id) {
            prop_assert!(t.running && t.since == *since, "a running ticket stays");
        } else if t.running {
            prop_assert_eq!(t.since, now);
            prop_assert!(held(None) <= line.limits.max);
            prop_assert!(cap.is_none_or(|cap| kind <= cap));
            prop_assert!(!waits.contains(&&t.kind), "first come within a kind");
        } else {
            let full = held(None) >= line.limits.max || cap.is_some_and(|cap| kind >= cap);
            prop_assert!(full, "a ticket waits only at a cap");
            waits.push(&t.kind);
        }
    }
    Ok(())
}

proptest! {
    #[test]
    fn prop_a_line_keeps_its_caps_its_order_and_its_running_tickets(first in limits(), ops in ops()) {
        let mut line = Line::new(of(first.0, first.1));
        let mut ids = Vec::new();
        for (op, now) in ops.into_iter().zip(1_u64..) {
            let runs = line.tickets.iter().filter(|(_, t)| t.running);
            let mut was: BTreeMap<u64, u64> = runs.map(|(id, t)| (*id, t.since)).collect();
            match op {
                Op::Join(kind) => {
                    let id = line.join(&Slot { kind, ..Slot::default() }, now);
                    prop_assert!(ids.last().is_none_or(|last| *last < id));
                    ids.push(id);
                }
                Op::Leave(_) if ids.is_empty() => line.leave(now, now),
                Op::Leave(at) => {
                    let id = ids.remove(at.index(ids.len()));
                    was.remove(&id);
                    line.leave(id, now);
                    prop_assert!(!line.running(id));
                }
                Op::Limit(max, kinds) => line.limit(of(max, kinds), now),
            }
            prop_assert!(line.tickets.iter().map(|(id, _)| id).eq(&ids));
            admitted(&line, &was, now)?;
            let tickets = || line.tickets.iter().map(|(_, t)| t);
            let want = tickets().filter(|t| t.running).chain(tickets().filter(|t| !t.running));
            prop_assert!(line.view().line.iter().eq(want), "running first, in join order");
        }
    }
}
