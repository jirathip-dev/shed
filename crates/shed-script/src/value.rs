use std::iter;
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

impl Settled {
    pub(crate) fn value(self) -> Option<Value> {
        match self {
            Self::Fulfilled(v) | Self::Rejected(v) => Some(v),
            Self::Pending => None,
        }
    }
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

type Found<'a> = &'a mut [Handle; 64];

fn scan<const N: usize>(
    mut units: impl Iterator<Item = [Option<Handle>; N]>,
    budget: usize,
    out: Found<'_>,
) -> (usize, usize, bool) {
    let (mut scanned, mut n) = (0, 0);
    while scanned < budget && n + N <= out.len() {
        let Some(unit) = units.next() else {
            return (scanned, n, false);
        };
        for handle in unit.into_iter().flatten() {
            if let Some(slot) = out.get_mut(n) {
                *slot = handle;
                n += 1;
            }
        }
        scanned += 1;
    }
    (scanned, n, units.next().is_some())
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
        out: Found<'_>,
    ) -> (usize, usize, bool) {
        match self {
            Self::Str(_) | Self::HostPath(_) => (0, 0, false),
            Self::Array(items) => scan(items.iter().skip(at).map(|v| [v.handle()]), budget, out),
            Self::Object(fields) => {
                let values = fields.iter().skip(at);
                scan(values.map(|(_, v)| [v.handle()]), budget, out)
            }
            Self::Scope { parent, slots } => {
                let slots = slots.iter().map(|v| v.handle());
                let all = iter::once(*parent).chain(slots).skip(at);
                scan(all.map(|h| [h]), budget, out)
            }
            Self::Closure { scope, .. } => scan(iter::once([*scope]).skip(at), budget, out),
            Self::Promise { state, waiters, .. } => {
                let settled = state.value().map(|v| [v.handle(), None]);
                let waiters = waiters.iter().map(|waiter| match *waiter {
                    Waiter::Task(h) | Waiter::Adopt(h) | Waiter::Race(h) => [Some(h), None],
                    Waiter::All(a, b, _) => [Some(a), Some(b)],
                });
                scan(settled.into_iter().chain(waiters).skip(at), budget, out)
            }
            Self::Task(task) => {
                let stack = task.stack.iter().map(|v| v.handle());
                let frames = task.frames.iter().map(|f| f.env);
                let handlers = task.handlers.iter().map(|h| h.env);
                let all = stack.chain(frames).chain(handlers);
                let all = all.chain(task.promise.map(Some)).skip(at);
                scan(all.map(|h| [h]), budget, out)
            }
        }
    }
}
