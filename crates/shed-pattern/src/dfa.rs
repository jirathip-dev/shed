use std::collections::HashMap;

use crate::compile::{ByteClasses, Inst};

pub(crate) const DFA_MAX_STATES: usize = 1024;
const UNKNOWN: u16 = 0;
const MATCH: u16 = 1;
const DEAD: u16 = 2;
const FIRST_STATE: u16 = 3;

pub(crate) struct DfaSpec<'a> {
    pub(crate) id: u64,
    pub(crate) prog: &'a [Inst],
    pub(crate) classes: &'a ByteClasses,
    pub(crate) fold: bool,
    pub(crate) start_anchored: bool,
}

#[derive(Clone, Copy)]
struct Boundary(u8);

impl Boundary {
    fn step(at_start: bool, prev_word: bool, next_word: bool) -> Self {
        Self(u8::from(at_start) | (u8::from(prev_word) << 2) | (u8::from(next_word) << 3))
    }

    fn eoi(at_start: bool, prev_word: bool) -> Self {
        Self(u8::from(at_start) | 2 | (u8::from(prev_word) << 2))
    }

    fn at_start(self) -> bool {
        (self.0 & 1) != 0
    }

    fn at_end(self) -> bool {
        (self.0 & 2) != 0
    }

    fn prev_word(self) -> bool {
        (self.0 & 4) != 0
    }

    fn next_word(self) -> bool {
        (self.0 & 8) != 0
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct StateKey {
    pcs: Box<[u16]>,
    at_start: bool,
    prev_word: bool,
}

#[derive(Default)]
pub(crate) struct DfaCache {
    pattern_id: u64,
    stride: usize,
    trans: Vec<u16>,
    eoi: Vec<u8>,
    states: Vec<StateKey>,
    intern: HashMap<StateKey, u16>,
    work_seen: Vec<u32>,
    work_gen: u32,
    work_stack: Vec<usize>,
    work_pcs: Vec<usize>,
    work_next: Vec<u16>,
}

impl DfaCache {
    pub(crate) fn is_match(&mut self, spec: &DfaSpec<'_>, bytes: &[u8]) -> Option<bool> {
        if self.pattern_id != spec.id {
            self.reset(spec.id, spec.prog.len(), spec.classes.count);
        }
        let mut state = FIRST_STATE;
        let stride = self.stride;
        let map = &spec.classes.map;
        for &b in bytes {
            if b >= 128 {
                return None;
            }
            let &cls = map.get(usize::from(b))?;
            let idx = usize::from(state) * stride + usize::from(cls);
            let mut next = self.trans.get(idx).copied().unwrap_or(UNKNOWN);
            if next <= DEAD {
                if next == UNKNOWN {
                    next = self.transition(spec, state, cls, idx)?;
                    if next == MATCH {
                        return Some(true);
                    }
                    if next == DEAD {
                        return Some(false);
                    }
                } else {
                    return Some(next == MATCH);
                }
            }
            state = next;
        }
        self.check_eoi(spec, state)
    }

    #[cfg(test)]
    pub(crate) fn sizes(&self) -> [usize; 4] {
        let rows = self.trans.len() / self.stride.max(1);
        [
            self.states.len(),
            self.intern.len(),
            self.eoi.len(),
            rows.saturating_sub(usize::from(FIRST_STATE)),
        ]
    }

    fn reset(&mut self, pattern_id: u64, prog_len: usize, num_classes: usize) {
        self.pattern_id = pattern_id;
        self.stride = num_classes.max(1);
        self.trans.clear();
        self.eoi.clear();
        self.states.clear();
        self.intern.clear();
        if self.work_seen.len() < prog_len {
            self.work_seen.resize(prog_len, 0);
        }
        let start = StateKey {
            pcs: Box::from([0u16]),
            at_start: true,
            prev_word: false,
        };
        self.states.push(start.clone());
        self.intern.insert(start, FIRST_STATE);
        self.trans
            .resize((usize::from(FIRST_STATE) + 1) * self.stride, UNKNOWN);
        self.eoi.push(0);
    }

    fn bump_gen(&mut self) {
        self.work_gen = self.work_gen.wrapping_add(1);
        if self.work_gen == 0 {
            self.work_seen.fill(0);
            self.work_gen = 1;
        }
    }

    fn close_assertions(&mut self, prog: &[Inst], b: Boundary) -> bool {
        self.work_pcs.clear();
        while let Some(pc) = self.work_stack.pop() {
            let Some(seen) = self.work_seen.get_mut(pc) else {
                continue;
            };
            if *seen == self.work_gen {
                continue;
            }
            *seen = self.work_gen;
            let holds = match prog.get(pc) {
                Some(Inst::Match) => return true,
                Some(Inst::Jmp(target)) => {
                    self.work_stack.push(*target);
                    continue;
                }
                Some(Inst::Split(a, b)) => {
                    self.work_stack.push(*b);
                    self.work_stack.push(*a);
                    continue;
                }
                Some(Inst::Start) => b.at_start(),
                Some(Inst::End) => b.at_end(),
                Some(Inst::Word) => b.prev_word() != b.next_word(),
                Some(Inst::NotWord) => b.prev_word() == b.next_word(),
                Some(_) => {
                    self.work_pcs.push(pc);
                    continue;
                }
                None => false,
            };
            if holds {
                self.work_stack.push(pc + 1);
            }
        }
        false
    }

    fn close_unconditional(&mut self, prog: &[Inst]) -> bool {
        self.work_next.clear();
        while let Some(pc) = self.work_stack.pop() {
            let Some(seen) = self.work_seen.get_mut(pc) else {
                continue;
            };
            if *seen == self.work_gen {
                continue;
            }
            *seen = self.work_gen;
            match prog.get(pc) {
                Some(Inst::Match) => return true,
                Some(Inst::Jmp(target)) => self.work_stack.push(*target),
                Some(Inst::Split(a, b)) => {
                    self.work_stack.push(*b);
                    self.work_stack.push(*a);
                }
                Some(Inst::Start) | None => {}
                Some(_) => {
                    if let Ok(pc16) = u16::try_from(pc) {
                        self.work_next.push(pc16);
                    }
                }
            }
        }
        false
    }

    fn store_trans(&mut self, idx: usize, val: u16) {
        if let Some(slot) = self.trans.get_mut(idx) {
            *slot = val;
        }
    }

    fn transition(&mut self, spec: &DfaSpec<'_>, state: u16, cls: u8, idx: usize) -> Option<u16> {
        let state_idx = usize::from(state.checked_sub(FIRST_STATE)?);
        let (at_start, prev_word) = {
            let key = self.states.get(state_idx)?;
            self.work_stack.clear();
            for &pc in &key.pcs {
                self.work_stack.push(usize::from(pc));
            }
            if !spec.start_anchored {
                self.work_stack.push(0);
            }
            (key.at_start, key.prev_word)
        };
        let next_word = spec
            .classes
            .word
            .get(usize::from(cls))
            .copied()
            .unwrap_or(false);
        let rep = spec
            .classes
            .reps
            .get(usize::from(cls))
            .copied()
            .unwrap_or(0);
        self.bump_gen();
        let b = Boundary::step(at_start, prev_word, next_word);
        if self.close_assertions(spec.prog, b) {
            self.store_trans(idx, MATCH);
            return Some(MATCH);
        }
        self.work_stack.clear();
        for &pc in &self.work_pcs {
            if spec
                .prog
                .get(pc)
                .is_some_and(|i| i.matches_ascii(rep, spec.fold))
            {
                self.work_stack.push(pc + 1);
            }
        }
        self.bump_gen();
        if self.close_unconditional(spec.prog) {
            self.store_trans(idx, MATCH);
            return Some(MATCH);
        }
        self.work_next.sort_unstable();
        if self.work_next.is_empty() && spec.start_anchored {
            self.store_trans(idx, DEAD);
            return Some(DEAD);
        }
        let next_key = StateKey {
            pcs: self.work_next.as_slice().into(),
            at_start: false,
            prev_word: next_word,
        };
        let next_id = if let Some(&existing) = self.intern.get(&next_key) {
            existing
        } else {
            if self.states.len() >= DFA_MAX_STATES {
                return None;
            }
            let id = FIRST_STATE.checked_add(u16::try_from(self.states.len()).ok()?)?;
            self.states.push(next_key.clone());
            self.intern.insert(next_key, id);
            self.trans.resize(self.trans.len() + self.stride, UNKNOWN);
            self.eoi.push(0);
            id
        };
        self.store_trans(idx, next_id);
        Some(next_id)
    }

    fn check_eoi(&mut self, spec: &DfaSpec<'_>, state: u16) -> Option<bool> {
        let state_idx = usize::from(state.checked_sub(FIRST_STATE)?);
        let cached = self.eoi.get(state_idx).copied().unwrap_or(0);
        if cached != 0 {
            return Some(cached == 2);
        }
        let (at_start, prev_word) = {
            let key = self.states.get(state_idx)?;
            self.work_stack.clear();
            for &pc in &key.pcs {
                self.work_stack.push(usize::from(pc));
            }
            if !spec.start_anchored {
                self.work_stack.push(0);
            }
            (key.at_start, key.prev_word)
        };
        self.bump_gen();
        let b = Boundary::eoi(at_start, prev_word);
        let hit = self.close_assertions(spec.prog, b);
        if let Some(slot) = self.eoi.get_mut(state_idx) {
            *slot = if hit { 2 } else { 1 };
        }
        Some(hit)
    }
}
