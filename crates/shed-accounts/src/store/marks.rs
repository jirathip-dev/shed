use super::{Reading, Unanswered, Unauthed};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Marks {
    pub(super) signed_in: bool,
    pub(super) checked_at: Option<u64>,
    pub(super) used_at: Option<u64>,
    pub(super) paid_at: Option<u64>,
    pub(super) limited_until: Option<u64>,
    pub(super) limits: u64,
    pub(super) rejected: Option<u64>,
    pub(super) preferred: bool,
    pub(super) fault: Option<Fault>,
    pub(super) unanswered: Option<Unanswered>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Fault {
    pub(super) at: u64,
    pub(super) tries: u32,
    pub(super) tried_at: Option<u64>,
}

/// What a check saw in the record as it began, to tell what changed since.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Saw {
    pub(super) checked_at: Option<u64>,
    pub(super) limits: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer<T> {
    NotAsked,
    Failed,
    Said(T),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Told {
    Checked {
        began: u64,
        saw: Saw,
        balance: Answer<bool>,
        status: Answer<bool>,
        usage: Answer<bool>,
    },
    Limited {
        at: u64,
        until: u64,
        guess: bool,
        used_at: Option<u64>,
    },
    Quota {
        used_at: u64,
    },
    Refused(u64),
    Preferred(bool),
    Fault {
        at: u64,
        saved_at: Option<u64>,
    },
    Other,
}

impl Marks {
    pub(super) fn of(r: &Reading) -> Self {
        let fault = |u: &Unauthed| Fault {
            at: u.at,
            tries: u.tries,
            tried_at: u.tried_at,
        };
        Self {
            signed_in: r.signed_in,
            checked_at: r.checked_at,
            used_at: r.usage.as_ref().map(|u| u.read_at),
            paid_at: r.balance.as_ref().map(|b| b.read_at),
            limited_until: r.limited_until,
            limits: r.limits,
            rejected: r.rejected,
            preferred: r.preferred,
            fault: r.unauthed.as_ref().map(fault),
            unanswered: r.unanswered,
        }
    }

    pub(super) fn worked(&self, by_usage: bool) -> Option<u64> {
        let worked = if by_usage {
            self.used_at
        } else {
            self.checked_at.filter(|_| self.signed_in)
        };
        worked.max(self.paid_at.filter(|_| !self.signed_in))
    }

    pub(super) fn overtook(&self, began: u64, saw: Saw) -> bool {
        self.checked_at != saw.checked_at && self.checked_at > Some(began)
    }

    pub(super) fn after(self, by_usage: bool, told: Told) -> Self {
        let mut next = self.changed(by_usage, told);
        let worked = self.worked(by_usage).max(next.worked(by_usage));
        next.fault = next.fault.filter(|f| worked <= Some(f.at));
        next
    }

    fn changed(mut self, by_usage: bool, told: Told) -> Self {
        match told {
            Told::Checked { began, saw, .. } if self.overtook(began, saw) => {}
            Told::Checked {
                began,
                saw,
                balance,
                status,
                usage,
            } => {
                let last = self.unanswered.map_or(0, |u| u.tries);
                let tried = Unanswered {
                    at: began,
                    tries: last.saturating_add(1),
                };
                let only_probes = status == Answer::NotAsked;
                if only_probes {
                    self.unanswered = None;
                }
                self.probed(tried, only_probes, balance);
                if balance == Answer::Said(true) {
                    self.paid_at = Some(began);
                }
                match status {
                    Answer::Said(signed_in) => {
                        self.signed_in = signed_in;
                        (self.checked_at, self.unanswered) = (Some(began), None);
                    }
                    Answer::Failed => self.unanswered = Some(tried),
                    Answer::NotAsked => {}
                }
                self.probed(tried, only_probes, usage);
                if usage == Answer::Said(true) && self.limits == saw.limits {
                    self.limited_until = None;
                }
                self.used_at = match usage {
                    Answer::NotAsked => self.used_at,
                    Answer::Failed => self.used_at.filter(|t| *t > began),
                    Answer::Said(_) => self.used_at.max(Some(began)),
                };
                self.fault = self.fault.map(|f| f.tried(began));
            }
            Told::Limited {
                at,
                until,
                guess,
                used_at,
            } => {
                self.signed_in |= self.checked_at.is_none_or(|t| t <= at);
                let known = self.limited_until.filter(|end| guess && *end > at);
                self.limited_until = known.or(Some(until));
                self.limits = self.limits.wrapping_add(1);
                self.used_at = self.used_at.max(used_at);
            }
            Told::Quota { used_at } => self.used_at = self.used_at.max(Some(used_at)),
            Told::Refused(saved_at) => self.rejected = Some(saved_at),
            Told::Preferred(preferred) => self.preferred = preferred,
            Told::Fault { at, saved_at } => {
                let worked = self.worked(by_usage).max(saved_at);
                let held = self.fault.filter(|f| worked <= Some(f.at));
                self.fault = Some(Fault {
                    at,
                    tries: held.map_or(0, |f| f.tries),
                    tried_at: held.map(|f| f.tried_at.unwrap_or(f.at)),
                });
            }
            Told::Other => {}
        }
        self
    }

    fn probed(&mut self, tried: Unanswered, only_probes: bool, said: Answer<bool>) {
        match said {
            Answer::Said(_) => self.checked_at = Some(tried.at),
            Answer::Failed if only_probes => self.unanswered = Some(tried),
            Answer::Failed | Answer::NotAsked => {}
        }
    }
}

impl Fault {
    fn tried(self, began: u64) -> Self {
        if began < self.at {
            return self;
        }
        Self {
            tries: self.tries.saturating_add(1),
            tried_at: Some(began),
            ..self
        }
    }
}

#[cfg(kani)]
#[path = "marks_laws.rs"]
mod laws;
