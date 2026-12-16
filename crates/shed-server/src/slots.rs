use std::collections::BTreeMap;

use crate::proto::{Slot, SlotLimits, Slots, Ticket};

mod held;

pub(crate) use held::{Held, Lease};

#[derive(Default)]
pub(crate) struct Line {
    limits: SlotLimits,
    tickets: Vec<(u64, Ticket)>,
    next: u64,
}

impl Line {
    pub(crate) fn new(limits: SlotLimits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    pub(crate) fn join(&mut self, slot: &Slot, now: u64) -> u64 {
        self.next += 1;
        let ticket = Ticket {
            kind: slot.kind.clone(),
            holder: slot.holder.clone(),
            cmd: slot.cmd.clone(),
            since: now,
            running: false,
        };
        self.tickets.push((self.next, ticket));
        self.admit(now);
        self.next
    }

    pub(crate) fn running(&self, id: u64) -> bool {
        self.tickets.iter().any(|(i, t)| *i == id && t.running)
    }

    pub(crate) fn leave(&mut self, id: u64, now: u64) {
        self.tickets.retain(|(i, _)| *i != id);
        self.admit(now);
    }

    pub(crate) fn limit(&mut self, limits: SlotLimits, now: u64) {
        self.limits = limits;
        self.admit(now);
    }

    fn admit(&mut self, now: u64) {
        let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
        let running = self.tickets.iter().filter(|(_, t)| t.running);
        for (_, t) in running {
            *kinds.entry(t.kind.clone()).or_default() += 1;
        }
        let mut all: u32 = kinds.values().sum();
        for (_, t) in self.tickets.iter_mut().filter(|(_, t)| !t.running) {
            if all >= self.limits.max {
                return;
            }
            let of_kind = kinds.entry(t.kind.clone()).or_default();
            if self
                .limits
                .kinds
                .get(&t.kind)
                .is_some_and(|l| *of_kind >= *l)
            {
                continue;
            }
            (t.running, t.since) = (true, now);
            (*of_kind, all) = (*of_kind + 1, all + 1);
        }
    }

    pub(crate) fn view(&self) -> Slots {
        let mut line: Vec<Ticket> = self.tickets.iter().map(|(_, t)| t.clone()).collect();
        line.sort_by_key(|t| !t.running);
        Slots {
            max: self.limits.max,
            kinds: self.limits.kinds.clone(),
            line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Case = (
        &'static str,
        u32,
        &'static [(&'static str, &'static str)],
        &'static [&'static str],
    );

    fn slot(kind: &str, holder: &str) -> Slot {
        let (kind, holder) = (kind.to_owned(), holder.to_owned());
        Slot {
            kind,
            holder,
            ..Slot::default()
        }
    }

    fn running(line: &Line) -> Vec<String> {
        let tickets = line.view().line.into_iter().filter(|t| t.running);
        tickets.map(|t| t.holder).collect()
    }

    #[test]
    fn admission_follows_the_orchestrators_cases() {
        let kinds = BTreeMap::from([("build".to_owned(), 1)]);
        let cases: [Case; 4] = [
            (
                "max: the fourth waits",
                3,
                &[("test", "a"), ("test", "b"), ("test", "c"), ("test", "d")],
                &["a", "b", "c"],
            ),
            (
                "kind: the second build waits",
                3,
                &[("build", "a"), ("build", "b")],
                &["a"],
            ),
            (
                "a kind-held ticket does not hold back the ones behind it",
                3,
                &[("build", "a"), ("build", "b"), ("test", "c")],
                &["a", "c"],
            ),
            ("max 0 admits none", 0, &[("test", "a")], &[]),
        ];
        for (case, max, joins, want) in cases {
            let limits = SlotLimits {
                max,
                kinds: kinds.clone(),
                ..SlotLimits::default()
            };
            let mut line = Line::new(limits);
            for (kind, holder) in joins {
                line.join(&slot(kind, holder), 1);
            }
            assert_eq!(running(&line), *want, "{case}");
        }
    }

    #[test]
    fn a_leaving_ticket_admits_the_next_in_order_and_running_lists_first() {
        let kinds = BTreeMap::from([("build".to_owned(), 1)]);
        let max = 2;
        let mut line = Line::new(SlotLimits {
            max,
            kinds,
            ..SlotLimits::default()
        });
        let a = line.join(&slot("build", "a"), 1);
        let b = line.join(&slot("build", "b"), 2);
        line.join(&slot("test", "c"), 3);
        line.join(&slot("test", "d"), 4);
        assert_eq!(running(&line), ["a", "c"]);
        line.leave(a, 9);
        assert!(line.running(b));
        let view = line.view();
        let order: Vec<_> = view
            .line
            .iter()
            .map(|t| (t.holder.as_str(), t.since))
            .collect();
        assert_eq!(order, [("b", 9), ("c", 3), ("d", 4)]);
        line.limit(SlotLimits::default(), 10);
        assert_eq!(running(&line), ["b", "c", "d"], "a raised max admits");
    }
}
