use shed_proto::{Balance, Cost, Drift, EndPhase, Money, SpendSource, Tokens, Usage, day_start};

use super::marks::{Answer, Marks, Saw, Told};
use super::spend::total;
use super::{Ends, Reading, Unauthed, Used};
use crate::check::{fell, merge_quota, merge_usage, month_of, with_why};
use crate::choice::fullest;

/// What a status command said.
#[derive(Debug, Clone, Default)]
pub struct Said {
    pub signed_in: bool,
    pub who: Option<String>,
    pub line: String,
}

/// What the balance probe answered.
#[derive(Debug, Clone)]
pub enum Asked {
    Read(Balance, String),
    Refused,
    Failed,
}

/// What one status check learned; what it did not ask is `None`.
#[derive(Debug, Clone, Default)]
pub struct Check {
    pub began: u64,
    pub saw: Saw,
    pub balance: Option<Asked>,
    pub drift: Option<Drift>,
    pub status: Option<Result<Said, String>>,
    pub usage: Option<Result<Usage, String>>,
}

/// What a writer learned of an account, never a record it read before; a `guess` is a limit whose end nothing told, a `paid` key another one of a record with a balance probe.
#[derive(Debug, Clone)]
pub enum Fact {
    Checked(Check),
    Limited {
        at: u64,
        until: u64,
        guess: bool,
        note: Option<String>,
        usage: Option<Usage>,
    },
    Quota(Usage),
    Drift(Drift),
    Refused(u64),
    Preferred(bool),
    Spent {
        agent: String,
        day: String,
        tokens: Tokens,
        cost: Option<Money>,
        monthly: bool,
    },
    Unauthed {
        session: String,
        at: u64,
        saved_at: Option<u64>,
    },
    SignedIn(u64),
    Ends(Option<String>),
    Warned(String),
    Aged(u64),
    Keyed {
        paid: bool,
    },
}

impl Fact {
    fn told(&self) -> Told {
        match self {
            Self::Checked(check) => Told::Checked {
                began: check.began,
                saw: check.saw,
                balance: match &check.balance {
                    None => Answer::NotAsked,
                    Some(Asked::Failed) => Answer::Failed,
                    Some(asked) => Answer::Said(matches!(asked, Asked::Read(..))),
                },
                status: answer(check.status.as_ref(), |said| said.signed_in),
                usage: check.under(),
            },
            Self::Limited {
                at,
                until,
                guess,
                usage,
                ..
            } => Told::Limited {
                at: *at,
                until: *until,
                guess: *guess,
                used_at: usage.as_ref().map(|u| u.read_at),
            },
            Self::Quota(usage) => Told::Quota {
                used_at: usage.read_at,
            },
            Self::Refused(saved_at) => Told::Refused(*saved_at),
            Self::Preferred(preferred) => Told::Preferred(*preferred),
            Self::Unauthed { at, saved_at, .. } => Told::Fault {
                at: *at,
                saved_at: *saved_at,
            },
            Self::Drift(_)
            | Self::Spent { .. }
            | Self::SignedIn(_)
            | Self::Ends(_)
            | Self::Warned(_)
            | Self::Aged(_)
            | Self::Keyed { .. } => Told::Other,
        }
    }
}

fn answer<T>(got: Option<&Result<T, String>>, said: impl Fn(&T) -> bool) -> Answer<bool> {
    match got {
        None => Answer::NotAsked,
        Some(Err(_)) => Answer::Failed,
        Some(Ok(it)) => Answer::Said(said(it)),
    }
}

impl Check {
    pub(super) fn under(&self) -> Answer<bool> {
        let under = |u: &Usage| fullest(u, self.began).is_some_and(|w| w.0 < 100);
        answer(self.usage.as_ref(), under)
    }

    pub(super) fn completed(&self) -> bool {
        matches!(self.balance, Some(Asked::Read(..) | Asked::Refused))
            || matches!(self.status, Some(Ok(_)))
            || matches!(self.usage, Some(Ok(_)))
    }
}

impl Reading {
    pub(super) fn worked(&self, by_usage: bool) -> Option<u64> {
        Marks::of(self).worked(by_usage)
    }
}

impl From<&Reading> for Saw {
    fn from(reading: &Reading) -> Self {
        Self {
            checked_at: reading.checked_at,
            limits: reading.limits,
        }
    }
}

pub(crate) fn step(by_usage: bool, was: Reading, fact: Fact) -> Reading {
    match fact {
        Fact::Keyed { paid } => return keyed(was, paid),
        Fact::Aged(cut) => return aged(was, cut),
        _ => {}
    }
    let marks = Marks::of(&was);
    let next = marks.after(by_usage, fact.told());
    let mut r = match fact {
        Fact::Checked(check) if marks.overtook(check.began, check.saw) => was,
        Fact::Checked(check) => checked(was, check),
        fact => learned(was, fact),
    };
    (r.signed_in, r.checked_at) = (next.signed_in, next.checked_at);
    (r.limited_until, r.limits) = (next.limited_until, next.limits);
    r.limit_note = r.limit_note.filter(|_| next.limited_until.is_some());
    (r.rejected, r.preferred) = (next.rejected, next.preferred);
    r.unanswered = next.unanswered;
    r.usage = r.usage.filter(|_| next.used_at.is_some());
    r.unauthed = r.unauthed.zip(next.fault).map(|(u, fault)| Unauthed {
        session: u.session,
        at: fault.at,
        tries: fault.tries,
        tried_at: fault.tried_at,
    });
    r
}

fn keyed(mut r: Reading, paid: bool) -> Reading {
    r.rejected = None;
    if paid {
        (r.balance, r.checked_at) = (None, None);
        (r.unanswered, r.unauthed) = (None, None);
    }
    r
}

fn aged(mut r: Reading, cut: u64) -> Reading {
    let kept = |day: &String| day_start(day).is_some_and(|t| t >= cut);
    r.daily.retain(|day, _| kept(day));
    r
}

fn learned(mut r: Reading, fact: Fact) -> Reading {
    match fact {
        Fact::Limited {
            at,
            guess,
            note,
            usage,
            ..
        } => {
            let known = guess && r.limited_until > Some(at);
            r.limit_note = r.limit_note.filter(|_| known).or(note);
            if let Some(read) = usage {
                r.usage = Some(newest(r.usage, read));
            }
        }
        Fact::Quota(usage) => {
            if r.usage.as_ref().is_none_or(|u| u.read_at <= usage.read_at) {
                r.usage = Some(merge_quota(r.usage, usage));
            }
        }
        Fact::Drift(drift) => r.drift = Some(drift),
        Fact::Spent {
            agent,
            day,
            tokens,
            cost,
            monthly,
        } => {
            if monthly {
                let (month, cost) = (month_of(&day), cost.clone());
                total(&mut r.spend, month, tokens, cost, SpendSource::Usage);
            }
            let used = r.daily.entry(day).or_default();
            let now = match used.remove(&agent) {
                Some(u) => Used {
                    tokens: u.tokens.plus(tokens),
                    cost: u.cost.plus(cost),
                },
                None => Used {
                    tokens,
                    cost: Cost::of(cost),
                },
            };
            used.insert(agent, now);
        }
        Fact::Unauthed { session, at, .. } => {
            r.unauthed = Some(Unauthed {
                session,
                at,
                tries: 0,
                tried_at: None,
            });
        }
        Fact::SignedIn(at) => {
            let begun = |e: &Ends| {
                let day = day_start(&e.on);
                day.is_some_and(|d| EndPhase::of(d, at) != EndPhase::Ends)
            };
            r.ends = r.ends.filter(|e| !begun(e));
        }
        Fact::Ends(on) => {
            let was = r.ends.take();
            r.ends = on.map(|on| Ends {
                warned: was.is_some_and(|e| e.on == on && e.warned),
                on,
            });
        }
        Fact::Warned(on) => {
            if let Some(ends) = r.ends.as_mut().filter(|e| e.on == on) {
                ends.warned = true;
            }
        }
        Fact::Checked(_)
        | Fact::Refused(_)
        | Fact::Preferred(_)
        | Fact::Aged(_)
        | Fact::Keyed { .. } => {}
    }
    r
}

fn newest(was: Option<Usage>, read: Usage) -> Usage {
    match was {
        Some(was) if was.read_at > read.read_at => merge_usage(Some(read), was),
        was => merge_usage(was, read),
    }
}

fn checked(mut r: Reading, check: Check) -> Reading {
    if let Some(Asked::Read(balance, month)) = check.balance
        && balance.total.is_finite()
    {
        if let Some(drop) = fell(r.balance.as_ref(), &balance) {
            let none = Tokens::default();
            total(&mut r.fell, &month, none, Some(drop), SpendSource::Balance);
        }
        r.balance = Some(balance);
    }
    r.drift = check.drift.or(r.drift);
    match check.status {
        Some(Ok(said)) => (r.who, r.line) = (said.who, said.line),
        Some(Err(why)) => r.line = why,
        None => {}
    }
    if let Some(read) = check.usage {
        r.line = with_why(&r.line, read.as_ref().err().map(String::as_str));
        if let Ok(usage) = read {
            r.usage = Some(newest(r.usage, usage));
        }
    }
    r
}
