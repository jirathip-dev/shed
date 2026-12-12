use std::sync::Arc;

use crate::builtins::BuiltinId;

/// A cell's place in the heap; only the heap makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Handle(pub(crate) usize);

/// One value. `Copy`: everything that can grow lives in the heap, behind a handle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    Ref(Handle),
    Native(Builtin),
    Method(Builtin, Handle),
}

/// A built-in identifier; only the built-ins' table makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Builtin {
    pub(crate) id: BuiltinId,
}

impl Value {
    /// The cell it holds on to, if any.
    #[must_use]
    pub fn handle(self) -> Option<Handle> {
        match self {
            Self::Ref(h) | Self::Method(_, h) => Some(h),
            _ => None,
        }
    }
}

/// What a handle points at.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Str(Box<str>),
    Array(Vec<Value>),
    Object(Vec<(Arc<str>, Value)>),
    Scope {
        parent: Option<Handle>,
        slots: Vec<Value>,
    },
    Closure {
        function: usize,
        scope: Option<Handle>,
    },
    Promise {
        state: Settled,
        waiters: Vec<Waiter>,
        left: usize,
    },
    HostPath(Box<str>),
    Task(Box<Task>),
}

/// A suspended async call; only the machine makes one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Task {
    pub(crate) frames: Vec<Frame>,
    pub(crate) stack: Vec<Value>,
    pub(crate) handlers: Vec<Handler>,
    pub(crate) promise: Option<Handle>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub(crate) code: usize,
    pub(crate) pc: usize,
    pub(crate) base: usize,
    pub(crate) env: Option<Handle>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Handler {
    pub(crate) frame: usize,
    pub(crate) pc: usize,
    pub(crate) stack: usize,
    pub(crate) env: Option<Handle>,
}

/// How a promise stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Settled {
    Pending,
    Fulfilled(Value),
    Rejected(Value),
}

/// What waits for a promise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiter {
    Task(Handle),
    Adopt(Handle),
    All(Handle, Handle, usize),
    Race(Handle),
}

const CELL: usize = 32;
pub(crate) const SLOT: usize = 16;

#[inline]
fn push_handle(out: &mut [Handle; 64], n: &mut usize, handle: Handle) {
    if let Some(slot) = out.get_mut(*n) {
        *slot = handle;
        *n += 1;
    }
}

fn scan_promise(
    state: Settled,
    waiters: &[Waiter],
    at: usize,
    budget: usize,
    out: &mut [Handle; 64],
) -> (usize, usize, bool) {
    let settled = match state {
        Settled::Fulfilled(v) | Settled::Rejected(v) => Some(v),
        Settled::Pending => None,
    };
    let offset = usize::from(settled.is_some());
    let total = offset.saturating_add(waiters.len());
    let mut cur = at;
    let mut scanned = 0;
    let mut n = 0;
    if cur == 0
        && let Some(v) = settled
        && scanned < budget
    {
        if let Some(h) = v.handle() {
            push_handle(out, &mut n, h);
        }
        cur = 1;
        scanned = 1;
    }
    let w_at = cur.saturating_sub(offset);
    for waiter in waiters.get(w_at..).unwrap_or_default() {
        if scanned >= budget || n + 2 > out.len() {
            break;
        }
        match *waiter {
            Waiter::Task(h) | Waiter::Adopt(h) | Waiter::Race(h) => push_handle(out, &mut n, h),
            Waiter::All(a, b, _) => {
                push_handle(out, &mut n, a);
                push_handle(out, &mut n, b);
            }
        }
        scanned += 1;
    }
    (scanned, n, at + scanned < total)
}

fn scan_task(
    task: &Task,
    at: usize,
    budget: usize,
    out: &mut [Handle; 64],
) -> (usize, usize, bool) {
    let s_end = task.stack.len();
    let f_end = s_end.saturating_add(task.frames.len());
    let h_end = f_end.saturating_add(task.handlers.len());
    let total = h_end.saturating_add(usize::from(task.promise.is_some()));
    let mut cur = at;
    let mut scanned = 0;
    let mut n = 0;
    if cur < s_end && scanned < budget && n < out.len() {
        let take = (s_end - cur).min(budget - scanned).min(out.len() - n);
        for v in task.stack.get(cur..cur + take).unwrap_or_default() {
            if let Some(h) = v.handle() {
                push_handle(out, &mut n, h);
            }
        }
        cur += take;
        scanned += take;
    }
    if cur >= s_end && cur < f_end && scanned < budget && n < out.len() {
        let start = cur - s_end;
        let take = (f_end - cur).min(budget - scanned).min(out.len() - n);
        for f in task.frames.get(start..start + take).unwrap_or_default() {
            if let Some(h) = f.env {
                push_handle(out, &mut n, h);
            }
        }
        cur += take;
        scanned += take;
    }
    if cur >= f_end && cur < h_end && scanned < budget && n < out.len() {
        let start = cur - f_end;
        let take = (h_end - cur).min(budget - scanned).min(out.len() - n);
        for h in task.handlers.get(start..start + take).unwrap_or_default() {
            if let Some(env) = h.env {
                push_handle(out, &mut n, env);
            }
        }
        cur += take;
        scanned += take;
    }
    if cur == h_end
        && let Some(p) = task.promise
        && scanned < budget
        && n < out.len()
    {
        push_handle(out, &mut n, p);
        scanned += 1;
    }
    (scanned, n, at + scanned < total)
}

impl Cell {
    /// What it counts toward the memory limit: 32, plus its text, 16 a slot, key bytes plus 16 a field.
    #[must_use]
    pub fn bytes(&self) -> usize {
        CELL.saturating_add(match self {
            Self::Str(text) | Self::HostPath(text) => text.len(),
            Self::Array(items) | Self::Scope { slots: items, .. } => {
                items.len().saturating_mul(SLOT)
            }
            Self::Object(fields) => fields.iter().fold(0, |sum, (key, _)| {
                sum.saturating_add(key.len()).saturating_add(SLOT)
            }),
            Self::Closure { .. } | Self::Promise { .. } => 0,
            Self::Task(task) => task
                .stack
                .len()
                .saturating_add(task.frames.len())
                .saturating_add(task.handlers.len())
                .saturating_mul(SLOT),
        })
    }

    #[inline]
    pub(crate) fn scan_children(
        &self,
        at: usize,
        budget: usize,
        out: &mut [Handle; 64],
    ) -> (usize, usize, bool) {
        match self {
            Self::Str(_) | Self::HostPath(_) => (0, 0, false),
            Self::Array(items) => {
                let rem = items.len().saturating_sub(at);
                let take = rem.min(budget).min(out.len());
                let mut n = 0;
                for v in items.get(at..at + take).unwrap_or_default() {
                    if let Some(h) = v.handle() {
                        push_handle(out, &mut n, h);
                    }
                }
                (take, n, at + take < items.len())
            }
            Self::Object(fields) => {
                let rem = fields.len().saturating_sub(at);
                let take = rem.min(budget).min(out.len());
                let mut n = 0;
                for (_, v) in fields.get(at..at + take).unwrap_or_default() {
                    if let Some(h) = v.handle() {
                        push_handle(out, &mut n, h);
                    }
                }
                (take, n, at + take < fields.len())
            }
            Self::Scope { parent, slots } => {
                let total = slots.len().saturating_add(1);
                let mut cur = at;
                let mut scanned = 0;
                let mut n = 0;
                if cur == 0 && scanned < budget {
                    if let Some(h) = *parent {
                        push_handle(out, &mut n, h);
                    }
                    cur = 1;
                    scanned = 1;
                }
                let slot_at = cur.saturating_sub(1);
                let rem = slots.len().saturating_sub(slot_at);
                let take = rem
                    .min(budget.saturating_sub(scanned))
                    .min(out.len().saturating_sub(n));
                for v in slots.get(slot_at..slot_at + take).unwrap_or_default() {
                    if let Some(h) = v.handle() {
                        push_handle(out, &mut n, h);
                    }
                }
                scanned += take;
                (scanned, n, at + scanned < total)
            }
            Self::Closure { scope, .. } => {
                if at == 0 && budget > 0 {
                    let mut n = 0;
                    if let Some(h) = *scope {
                        push_handle(out, &mut n, h);
                    }
                    (1, n, false)
                } else {
                    (0, 0, false)
                }
            }
            Self::Promise { state, waiters, .. } => scan_promise(*state, waiters, at, budget, out),
            Self::Task(task) => scan_task(task, at, budget, out),
        }
    }
}
