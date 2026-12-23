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

    fn held(&self, kind: Option<&str>) -> u32 {
        let of_kind = |t: &Ticket| kind.is_none_or(|k| t.kind == k);
        let held = self.tickets.iter().filter(|(_, t)| t.running && of_kind(t));
        held.fold(0, |n, _| n + 1)
    }

    fn admit(&mut self, now: u64) {
        for at in 0..self.tickets.len() {
            let Some((_, t)) = self.tickets.get(at).filter(|(_, t)| !t.running) else {
                continue;
            };
            if self.held(None) >= self.limits.max {
                return;
            }
            let cap = self.limits.kinds.get(&t.kind);
            if cap.is_some_and(|cap| self.held(Some(&t.kind)) >= *cap) {
                continue;
            }
            if let Some((_, t)) = self.tickets.get_mut(at) {
                (t.running, t.since) = (true, now);
            }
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
mod props;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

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

#[cfg(kani)]
mod laws {
    use std::collections::BTreeMap;

    use super::*;

    fn any_kind() -> String {
        String::from(char::from(b'a' + kani::any::<bool>() as u8))
    }

    fn any_limits(capped: bool) -> SlotLimits {
        let mut kinds = BTreeMap::new();
        if capped {
            kinds.insert("a".to_owned(), kani::any());
        }
        SlotLimits {
            machine: None,
            max: kani::any(),
            kinds,
        }
    }

    fn any_line<const N: usize>(capped: bool) -> (Line, [bool; N]) {
        let was: [bool; N] = kani::any();
        let mut line = Line::new(any_limits(capped));
        line.tickets.reserve(N + 1);
        for running in was {
            line.next += 1;
            let ticket = Ticket {
                kind: any_kind(),
                holder: String::new(),
                cmd: String::new(),
                since: 0,
                running,
            };
            line.tickets.push((line.next, ticket));
        }
        (line, was)
    }

    fn check<const N: usize>(line: &Line, was: [bool; N], now: u64) {
        let capped = |t: &Ticket| t.kind.as_bytes()[0] == b'a';
        let cap = line.limits.kinds.get("a").copied();
        let (mut all, mut of_a) = (0, 0);
        for (_, t) in &line.tickets {
            all += u32::from(t.running);
            of_a += u32::from(t.running && capped(t));
        }
        let mut waiting = [false; 2];
        for (id, t) in &line.tickets {
            let was = was.get(*id as usize - 1).is_some_and(|w| *w);
            let kind = usize::from(capped(t));
            assert!(t.running || !was);
            if t.running && !was {
                assert!(t.since == now && !waiting[kind] && all <= line.limits.max);
                assert!(!capped(t) || cap.is_none_or(|c| of_a <= c));
            }
            if !t.running {
                let full = capped(t) && cap.is_some_and(|c| of_a >= c);
                assert!(all >= line.limits.max || full);
                waiting[kind] = true;
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn a_join_keeps_order_and_the_global_cap() {
        let (mut line, was) = any_line::<1>(true);
        let now = kani::any();
        let slot = Slot {
            kind: any_kind(),
            holder: String::new(),
            cmd: String::new(),
            wait_s: 0,
        };
        let id = line.join(&slot, now);
        assert!(id == 2 && line.tickets.len() == 2);
        assert!(line.running(id) == line.tickets[1].1.running);
        check(&line, was, now);
        core::mem::forget(line);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn a_leave_frees_only_its_own_slot() {
        let (mut line, was) = any_line::<2>(true);
        let (now, gone) = (kani::any(), kani::any());
        line.leave(gone, now);
        let left = if (1..=2).contains(&gone) { 1 } else { 2 };
        assert!(line.tickets.len() == left && !line.running(gone));
        check(&line, was, now);
        core::mem::forget(line);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn new_limits_stop_no_running_ticket() {
        let (mut line, was) = any_line::<2>(false);
        let now = kani::any();
        line.limit(any_limits(true), now);
        check(&line, was, now);
        core::mem::forget(line);
    }
}
