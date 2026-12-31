use std::cmp::Ordering;
use std::collections::VecDeque;
use std::fmt;
use std::future::poll_fn;
use std::iter;
use std::sync::Arc;
use std::task::Poll;

use serde_json::Value as Json;
use shed_pattern::Pattern;

use crate::ast::{Binary, Pos};
use crate::builtins::{self, BuiltinId, Group, prelude};
use crate::compile::{Code, Compiled, Op};
use crate::heap::{Full, Heap};
use crate::json;
use crate::task::Asked;
use crate::value::{Builtin, Cell, Frame, Handle, Handler, Settled, Value};
use crate::{Call, Host, HostError, Program, ScriptError};

const SLICE: u64 = 10_000;
const IN_FLIGHT: usize = 32;

/// What a run may use before it is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Instructions, one each.
    pub fuel: u64,
    /// Bytes held by live values.
    pub memory: usize,
    /// Frames in one task.
    pub depth: usize,
    /// `shed` calls, refused ones included.
    pub calls: u64,
    /// Bytes of `console` lines.
    pub logs: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fuel: 50_000_000,
            memory: 64 << 20,
            depth: 200,
            calls: 2_000,
            logs: 64 << 10,
        }
    }
}

/// The limit that stopped a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Fuel,
    Memory,
    Depth,
    Logs,
    Calls,
    Deadline,
    Reply,
}

/// What a run cost, exactly: the same program gives the same counts on every machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Instructions run.
    pub steps: u64,
    /// The most that was live after a collection, or at the end.
    pub peak_bytes: usize,
    /// Collections finished.
    pub collections: u64,
    /// The cells and slots the largest collection visited.
    pub largest_collection: u64,
    /// `shed` calls made, refused ones included.
    pub calls: u64,
}

/// What one slice of a run came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    More,
    Waiting,
    Done(Result<Json, ScriptError>),
}

pub(crate) enum Flow {
    Throw(Value),
    Error(&'static str, String),
    Collect,
    Limit(Limit),
    Return(Value),
}

pub(crate) type Done<T = ()> = Result<T, Flow>;

type Moved<'a> = (usize, usize, usize, &'a [Op]);

pub(crate) fn lost(what: &str) -> Flow {
    Flow::Error("Error", what.into())
}

pub(crate) fn type_error<T>(message: impl Into<String>) -> Done<T> {
    Err(Flow::Error("TypeError", message.into()))
}

pub(crate) fn full(full: Full) -> Flow {
    match full {
        Full::Collect => Flow::Collect,
        Full::Memory => Flow::Limit(Limit::Memory),
    }
}

fn ix(at: u32) -> usize {
    usize::try_from(at).unwrap_or(usize::MAX)
}

pub(crate) fn count(len: usize) -> Value {
    Value::Number(u32::try_from(len).map_or(f64::INFINITY, f64::from))
}

pub(crate) fn magnitude(x: f64) -> u64 {
    let bits = x.abs().to_bits();
    let Some(exp) = (bits >> 52).checked_sub(1023) else {
        return 0;
    };
    let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
    match exp {
        0..=52 => mantissa >> (52 - exp),
        53..=63 => mantissa << (exp - 52),
        _ => u64::MAX,
    }
}

pub(crate) fn index(x: f64) -> Option<usize> {
    let whole = (0.0..4_294_967_296.0).contains(&x) && x.fract() == 0.0;
    whole.then(|| usize::try_from(magnitude(x)).ok()).flatten()
}

pub(crate) fn safe_i64(x: f64) -> Option<i64> {
    if x.fract() != 0.0 || x.abs() > 9_007_199_254_740_992.0 {
        return None;
    }
    let size = i64::try_from(magnitude(x)).ok()?;
    Some(if x < 0.0 { -size } else { size })
}

pub(crate) fn write_number(out: &mut impl fmt::Write, x: f64) -> fmt::Result {
    if let Some(n) = safe_i64(x) {
        return write!(out, "{n}");
    }
    if x.is_nan() {
        return out.write_str("NaN");
    }
    if x.is_infinite() {
        return out.write_str(if x > 0.0 { "Infinity" } else { "-Infinity" });
    }
    if x < 0.0 {
        out.write_char('-')?;
    }
    let exp_form = format!("{:e}", x.abs());
    let (mantissa, exp) = exp_form.split_once('e').unwrap_or((&exp_form, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let k = i64::try_from(digits.len()).unwrap_or(0);
    let e = exp.parse::<i64>().unwrap_or(0) + 1;
    let zeros = |n: i64| "0".repeat(usize::try_from(n).unwrap_or(0));
    if k <= e && e <= 21 {
        out.write_str(&digits)?;
        out.write_str(&zeros(e - k))?;
    } else if 0 < e && e <= 21 {
        let split = usize::try_from(e).unwrap_or(0).min(digits.len());
        let (int, frac) = digits.split_at(split);
        out.write_str(int)?;
        out.write_char('.')?;
        out.write_str(frac)?;
    } else if -6 < e && e <= 0 {
        out.write_str("0.")?;
        out.write_str(&zeros(-e))?;
        out.write_str(&digits)?;
    } else {
        let (first, rest) = digits.split_at(1.min(digits.len()));
        out.write_str(first)?;
        if !rest.is_empty() {
            out.write_char('.')?;
            out.write_str(rest)?;
        }
        out.write_char('e')?;
        out.write_char(if e > 0 { '+' } else { '-' })?;
        write!(out, "{}", (e - 1).abs())?;
    }
    Ok(())
}

pub(crate) fn number_text(x: f64) -> String {
    let mut out = String::new();
    write_number(&mut out, x).ok();
    out
}

#[inline]
fn num_binary(op: Binary, x: f64, y: f64) -> Value {
    match op {
        Binary::Add => Value::Number(x + y),
        Binary::Sub => Value::Number(x - y),
        Binary::Mul => Value::Number(x * y),
        Binary::Div => Value::Number(x / y),
        Binary::Rem => Value::Number(x % y),
        Binary::Pow => Value::Number(x.powf(y)),
        Binary::Eq => Value::Bool(x.partial_cmp(&y) == Some(Ordering::Equal)),
        Binary::Ne => Value::Bool(x.partial_cmp(&y) != Some(Ordering::Equal)),
        Binary::Lt => Value::Bool(x < y),
        Binary::Le => Value::Bool(x <= y),
        Binary::Gt => Value::Bool(x > y),
        Binary::Ge => Value::Bool(x >= y),
    }
}

#[inline]
fn code_for(prog: &Compiled, at: usize) -> Option<&Code> {
    match at.checked_sub(prog.code.len()) {
        None => prog.code.get(at),
        Some(at) => prelude().compiled.code.get(at),
    }
}

#[inline]
fn ops_for(prog: &Compiled, at: usize) -> &[Op] {
    code_for(prog, at).map_or(&[], |c| c.ops.as_slice())
}

#[inline]
fn string_for(prog: &Compiled, code_id: usize, at: u32) -> Option<&Arc<str>> {
    let unit = if code_id < prog.code.len() {
        prog
    } else {
        &prelude().compiled
    };
    unit.strings.get(ix(at))
}

/// One run of a program: its heap, tasks, calls in flight and counters. Drop it to cancel.
pub struct Run<'h, H: Host> {
    pub(crate) host: &'h H,
    program: Arc<Compiled>,
    pub(crate) limits: Limits,
    pub(crate) heap: Heap,
    pub(crate) stack: Vec<Value>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) handlers: Vec<Handler>,
    pub(crate) promise: Handle,
    pub(crate) main: Handle,
    pub(crate) main_task: Option<Handle>,
    pub(crate) ready: VecDeque<(Handle, Settled)>,
    pub(crate) queued: VecDeque<(Asked, Json)>,
    pub(crate) flight: Vec<(Asked, Call<'h>)>,
    pub(crate) answered: VecDeque<(Asked, Result<Json, HostError>)>,
    pub(crate) unhandled: Vec<(Handle, Pos)>,
    pub(crate) calls: u64,
    strings: Vec<Handle>,
    prelude_strings: Vec<Option<Handle>>,
    pub(crate) patterns: Vec<(Box<str>, Pattern)>,
    pub(crate) logs: Vec<String>,
    pub(crate) logged: usize,
    pub(crate) steps: u64,
    pub(crate) result_pos: Pos,
    pub(crate) retries: u8,
    pub(crate) compiled: bool,
    pub(crate) done: Option<Result<Json, ScriptError>>,
}

impl<'h, H: Host> Run<'h, H> {
    /// A run of `program`, stopped by `limits`, reaching out through `host`; nothing runs until [`Run::step`].
    #[must_use]
    pub fn new(program: &Program, limits: Limits, host: &'h H) -> Self {
        let mut run = Self {
            host,
            program: Arc::clone(&program.compiled),
            limits,
            heap: Heap::new(limits.memory),
            stack: Vec::new(),
            frames: Vec::new(),
            handlers: Vec::new(),
            promise: Handle(0),
            main: Handle(0),
            main_task: None,
            ready: VecDeque::new(),
            queued: VecDeque::new(),
            flight: Vec::new(),
            answered: VecDeque::new(),
            unhandled: Vec::new(),
            calls: 0,
            strings: Vec::new(),
            prelude_strings: Vec::new(),
            patterns: Vec::new(),
            logs: Vec::new(),
            logged: 0,
            steps: 0,
            result_pos: Pos { line: 1, column: 1 },
            retries: 0,
            compiled: false,
            done: None,
        };
        let Ok(main) = run.promise_cell(0) else {
            run.stop(Limit::Memory);
            return run;
        };
        (run.promise, run.main) = (main, main);
        let program = Arc::clone(&run.program);
        for text in &program.strings {
            let Ok(handle) = run.heap.alloc(Cell::Str(text.as_ref().into())) else {
                run.stop(Limit::Memory);
                return run;
            };
            run.strings.push(handle);
        }
        let locals = program.code.first().map_or(0, |c| c.locals);
        run.stack.resize(locals, Value::Undefined);
        run.frames.push(Frame {
            code: 0,
            pc: 0,
            base: 0,
            env: None,
        });
        run
    }
}

impl<H: Host> Run<'_, H> {
    /// Starts the slice's calls (32 in flight at most) and takes the ready answers; after `Waiting`, waits for one.
    pub async fn settle(&mut self) {
        while self.flight.len() < IN_FLIGHT
            && let Some((asked, params)) = self.queued.pop_front()
        {
            let call = self.host.call(&asked.method, params);
            self.flight.push((asked, call));
        }
        let wait = self.waiting();
        let (flight, answered) = (&mut self.flight, &mut self.answered);
        poll_fn(|cx| {
            let before = answered.len();
            let mut at = 0;
            while let Some((_, call)) = flight.get_mut(at) {
                match call.as_mut().poll(cx) {
                    Poll::Ready(answer) => {
                        let (asked, _) = flight.remove(at);
                        answered.push_back((asked, answer));
                    }
                    Poll::Pending => at += 1,
                }
            }
            if answered.len() > before || !wait || flight.is_empty() {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    /// Ends the run at an outside limit (deadline, reply) where the main task is, naming and dropping calls in flight.
    pub fn stopped(&mut self, limit: Limit) -> ScriptError {
        self.stop(limit);
        match &self.done {
            Some(Err(error)) => error.clone(),
            _ => self.uncaught(Value::Undefined, self.pos()),
        }
    }

    /// Runs one slice: at most 10,000 steps or units of collecting, and one pattern compiled.
    pub fn step(&mut self) -> Step {
        let (start, mut collected) = (self.steps, 0);
        self.compiled = false;
        loop {
            let units = self.steps.saturating_sub(start) + collected;
            if self.done.is_some() || self.compiled || units >= SLICE {
                break;
            }
            if self.heap.collecting() || self.heap.wants_collection() {
                let roots = if self.heap.collecting() {
                    Vec::new()
                } else {
                    self.roots()
                };
                collected += self.heap.collect(&roots, SLICE - units).max(1);
                continue;
            }
            if self.frames.is_empty() {
                if self.resume() {
                    continue;
                }
                break;
            }
            if self.steps >= self.limits.fuel {
                self.stop(Limit::Fuel);
                break;
            }
            let budget = (SLICE - units).min(self.limits.fuel - self.steps);
            if let Err(flow) = self.run_slice(budget) {
                self.flow(flow);
            }
        }
        match &self.done {
            Some(done) => Step::Done(done.clone()),
            None if self.waiting() => Step::Waiting,
            None => Step::More,
        }
    }

    fn pause(&mut self, pc: usize, ran: u64) {
        if let Some(frame) = self.frames.last_mut() {
            frame.pc = pc;
        }
        self.steps += ran;
        if ran > 1 {
            self.retries = 0;
        }
    }

    fn run_slice(&mut self, mut budget: u64) -> Done {
        let prog = Arc::clone(&self.program);
        let Some(frame) = self.frames.last() else {
            return Ok(());
        };
        let (mut code_id, mut pc, mut base) = (frame.code, frame.pc, frame.base);
        let mut ops = ops_for(&prog, code_id);
        let mut ran: u64 = 0;
        while ran < budget {
            let Some(&op) = ops.get(pc) else {
                self.pause(pc + 1, ran + 1);
                return Err(lost("the code ended without a return"));
            };
            pc += 1;
            ran += 1;
            let moved = match self.fast_op(&prog, op, code_id, base, &mut pc) {
                Some(Ok(())) => continue,
                Some(Err(flow)) => Err(flow),
                None => match op {
                    Op::Call(argc) if let Some(called) = self.fast_call(&prog, ix(argc), pc) => {
                        called
                    }
                    Op::Return => self.fast_return(&prog),
                    _ => {
                        self.pause(pc, ran);
                        budget = budget.saturating_sub(ran);
                        ran = 0;
                        let before = self.steps;
                        self.exec_slow(op)?;
                        self.retries = 0;
                        budget = budget.saturating_sub(self.steps.saturating_sub(before));
                        if self.heap.wants_collection()
                            || self.frames.is_empty()
                            || self.compiled
                            || self.steps >= self.limits.fuel
                        {
                            return Ok(());
                        }
                        if let Some(frame) = self.frames.last() {
                            if frame.code != code_id {
                                code_id = frame.code;
                                ops = ops_for(&prog, code_id);
                            }
                            (pc, base) = (frame.pc, frame.base);
                        }
                        continue;
                    }
                },
            };
            match moved {
                Ok(to) => (code_id, pc, base, ops) = to,
                Err(flow) => {
                    self.pause(pc, ran);
                    return Err(flow);
                }
            }
        }
        self.pause(pc, ran);
        if ran > 0 {
            self.retries = 0;
        }
        Ok(())
    }

    #[inline]
    fn fast_op(
        &mut self,
        prog: &Compiled,
        op: Op,
        code_id: usize,
        base: usize,
        pc: &mut usize,
    ) -> Option<Done> {
        match op {
            Op::Reg(r) => {
                let v = self.stack.get(base + ix(r)).copied();
                self.stack.push(v.unwrap_or(Value::Undefined));
            }
            Op::SetReg(r) => {
                let v = self.pop();
                if let Some(slot) = self.stack.get_mut(base + ix(r)) {
                    *slot = v;
                }
            }
            Op::Num(x) => self.stack.push(Value::Number(x)),
            Op::Bool(b) => self.stack.push(Value::Bool(b)),
            Op::Undefined => self.stack.push(Value::Undefined),
            Op::Null => self.stack.push(Value::Null),
            Op::Pop => {
                self.stack.pop();
            }
            Op::Dup => self.stack.push(self.peek(0)),
            Op::Jump(to) => *pc = ix(to),
            Op::IfFalse(to) => {
                let v = self.pop();
                if !self.truthy(v) {
                    *pc = ix(to);
                }
            }
            Op::IfTrue(to) => {
                let v = self.pop();
                if self.truthy(v) {
                    *pc = ix(to);
                }
            }
            Op::Inc(delta) if let Some(Value::Number(x)) = self.stack.last_mut() => {
                *x += delta;
            }
            Op::Str(at) if code_id < prog.code.len() => {
                let s = self.strings.get(ix(at)).copied();
                self.stack.push(s.map_or(Value::Undefined, Value::Ref));
            }
            Op::Binary(bop)
                if let (Value::Number(x), Value::Number(y)) = (self.peek(1), self.peek(0)) =>
            {
                self.stack.pop();
                if let Some(slot) = self.stack.last_mut() {
                    *slot = num_binary(bop, x, y);
                }
            }
            Op::Get(at) if self.host_path(self.peek(0)).is_none() => {
                let name = string_for(prog, code_id, at).map_or("", AsRef::as_ref);
                match self.get(self.peek(0), name) {
                    Ok(v) => self.replace(1, v),
                    Err(flow) => return Some(Err(flow)),
                }
            }
            Op::GetIndex
                if let (Some(Cell::Array(items)), Value::Number(x)) =
                    (self.cell(self.peek(1)), self.peek(0)) =>
            {
                let v = index(x)
                    .and_then(|i| items.get(i).copied())
                    .unwrap_or(Value::Undefined);
                self.replace(2, v);
            }
            Op::SetIndex
                if let (Value::Ref(h), Value::Number(x), v) =
                    (self.peek(2), self.peek(1), self.peek(0))
                    && let Some(i) = index(x)
                    && let Some(Cell::Array(items)) = self.heap.cell_mut(h)
                    && let Some(slot) = items.get_mut(i) =>
            {
                *slot = v;
                self.replace(3, v);
            }
            _ => return None,
        }
        Some(Ok(()))
    }

    #[inline]
    fn fast_call<'a>(
        &mut self,
        prog: &'a Compiled,
        argc: usize,
        pc: usize,
    ) -> Option<Done<Moved<'a>>> {
        let at = self.stack.len().saturating_sub(argc + 1);
        let Value::Ref(h) = self.stack.get(at).copied()? else {
            return None;
        };
        let &Cell::Closure { function, scope } = self.heap.get(h)? else {
            return None;
        };
        let code = code_for(prog, function)?;
        if code.is_async || code.rest {
            return None;
        }
        if let Some(frame) = self.frames.last_mut() {
            frame.pc = pc;
        }
        if self.frames.len() >= self.limits.depth {
            return Some(Err(Flow::Limit(Limit::Depth)));
        }
        let base = at + 1;
        let params = code.params;
        if argc > params {
            self.stack.truncate(base + params);
        }
        self.stack
            .resize(base + code.locals.max(params), Value::Undefined);
        self.frames.push(Frame {
            code: function,
            pc: 0,
            base,
            env: scope,
        });
        Some(Ok((function, 0, base, code.ops.as_slice())))
    }

    #[inline]
    fn fast_return<'a>(&mut self, prog: &'a Compiled) -> Done<Moved<'a>> {
        let v = self.pop();
        if self.frames.len() <= 1 {
            return Err(Flow::Return(v));
        }
        let frame = self.frames.pop();
        let depth = self.frames.len();
        while self.handlers.last().is_some_and(|h| h.frame >= depth) {
            self.handlers.pop();
        }
        match (frame, self.frames.last()) {
            (Some(frame), Some(caller)) => {
                self.stack.truncate(frame.base.saturating_sub(1));
                self.stack.push(v);
                let ops = ops_for(prog, caller.code);
                Ok((caller.code, caller.pc, caller.base, ops))
            }
            _ => Err(Flow::Return(v)),
        }
    }

    /// The `console` lines so far, one an entry.
    #[must_use]
    pub fn logs(&self) -> &[String] {
        &self.logs
    }

    /// What the run has cost so far.
    #[must_use]
    pub fn counts(&self) -> Counts {
        let heap = self.heap.counts();
        Counts {
            steps: self.steps,
            peak_bytes: heap.peak_bytes.max(self.heap.bytes()),
            collections: heap.collections,
            largest_collection: heap.largest_collection,
            calls: self.calls,
        }
    }

    pub(crate) fn program_len(&self) -> usize {
        self.program.code.len()
    }

    pub(crate) fn roots(&self) -> Vec<Handle> {
        let refs = self.stack.iter().filter_map(|v| v.handle());
        let envs = self.frames.iter().filter_map(|f| f.env);
        let handlers = self.handlers.iter().filter_map(|h| h.env);
        let ready = self.ready.iter().flat_map(|(task, outcome)| {
            let value = outcome.value().and_then(Value::handle);
            iter::once(*task).chain(value)
        });
        let queued = self.queued.iter().map(|(a, _)| a.promise);
        let flight = self.flight.iter().map(|(a, _)| a.promise);
        let answered = self.answered.iter().map(|(a, _)| a.promise);
        let unhandled = self.unhandled.iter().map(|(h, _)| *h);
        let prelude_strs = self.prelude_strings.iter().flatten().copied();
        refs.chain(envs)
            .chain(handlers)
            .chain(self.strings.iter().copied())
            .chain(prelude_strs)
            .chain([self.promise, self.main])
            .chain(self.main_task)
            .chain(ready)
            .chain(queued)
            .chain(flight)
            .chain(answered)
            .chain(unhandled)
            .collect()
    }

    fn code(&self, at: usize) -> Option<&Code> {
        code_for(&self.program, at)
    }

    fn in_prelude(&self) -> bool {
        self.frames
            .last()
            .is_some_and(|f| f.code >= self.program.code.len())
    }

    pub(crate) fn pos(&self) -> Pos {
        self.pos_in(&self.frames)
    }

    pub(crate) fn pos_in(&self, frames: &[Frame]) -> Pos {
        frames
            .iter()
            .rev()
            .find(|f| f.code < self.program.code.len())
            .and_then(|f| self.code(f.code)?.at.get(f.pc.checked_sub(1)?).copied())
            .unwrap_or(Pos { line: 1, column: 1 })
    }

    pub(crate) fn stop(&mut self, limit: Limit) {
        let pos = match limit {
            Limit::Deadline | Limit::Reply => self.main_pos(),
            _ if self.frames.is_empty() => self.main_pos(),
            _ => self.pos(),
        };
        self.stop_at(limit, pos);
    }

    pub(crate) fn stop_at(&mut self, limit: Limit, pos: Pos) {
        let in_flight = self.drop_calls();
        let Limits {
            fuel,
            memory,
            depth,
            calls,
            logs,
        } = self.limits;
        let (code, at, why) = match limit {
            Limit::Fuel => (
                "FUEL",
                format!("after {fuel} steps"),
                "a loop that does not end, or too much work for one script",
            ),
            Limit::Memory => (
                "MEMORY",
                format!("at {memory} bytes of live values"),
                "keep less, and return only what is needed",
            ),
            Limit::Depth => (
                "DEPTH",
                format!("at {depth} nested calls"),
                "recursion too deep, use a loop",
            ),
            Limit::Logs => (
                "LOGS",
                format!("at {logs} bytes of console lines"),
                "log less",
            ),
            Limit::Calls => (
                "CALLS",
                format!("at {calls} shed calls"),
                "do more in each call, or split the script",
            ),
            Limit::Deadline => ("DEADLINE", "at the deadline".into(), ""),
            Limit::Reply => ("REPLY_LIMIT", String::new(), ""),
        };
        let message = match limit {
            Limit::Reply => "the reply is over its limit: return less".into(),
            Limit::Deadline if in_flight.is_empty() => format!("stopped {at}"),
            Limit::Deadline => format!("stopped {at}; in flight: {}", in_flight.join(", ")),
            _ => format!("stopped {at}: {why}"),
        };
        self.done = Some(Err(ScriptError {
            name: "LimitError".into(),
            message,
            line: pos.line,
            column: pos.column,
            code: Some(code.into()),
            method: None,
        }));
    }

    pub(crate) fn flow(&mut self, flow: Flow) {
        let thrown = match flow {
            Flow::Collect => return self.retry(),
            Flow::Limit(limit) => return self.stop(limit),
            Flow::Return(value) => return self.end_task(Settled::Fulfilled(value)),
            Flow::Throw(value) => value,
            Flow::Error(name, message) => match self.error(name, &message) {
                Ok(value) => value,
                Err(Flow::Limit(limit)) => return self.stop(limit),
                Err(_) => return self.retry(),
            },
        };
        let Some(h) = self.handlers.pop() else {
            return self.end_task(Settled::Rejected(thrown));
        };
        self.frames.truncate(h.frame + 1);
        self.stack.truncate(h.stack);
        if let Some(frame) = self.frames.last_mut() {
            frame.env = h.env;
            frame.pc = h.pc;
        }
        self.stack.push(thrown);
    }

    pub(crate) fn retry(&mut self) {
        if self.collect_again() {
            self.steps -= 1;
            if let Some(frame) = self.frames.last_mut() {
                frame.pc -= 1;
            }
        }
    }

    pub(crate) fn collect_again(&mut self) -> bool {
        self.retries += 1;
        if self.retries > 2 {
            self.stop(Limit::Memory);
            return false;
        }
        if !self.heap.collecting() {
            let roots = self.roots();
            self.heap.collect(&roots, 1);
        }
        true
    }

    pub(crate) fn alloc(&mut self, cell: Cell) -> Done<Value> {
        self.heap.alloc(cell).map(Value::Ref).map_err(full)
    }

    pub(crate) fn string(&mut self, text: impl Into<Box<str>>) -> Done<Value> {
        self.alloc(Cell::Str(text.into()))
    }

    pub(crate) fn ascii_string(&mut self, text: impl Into<Box<str>>) -> Done<Value> {
        self.heap
            .alloc_ascii_str(text.into())
            .map(Value::Ref)
            .map_err(full)
    }

    fn prelude_str(&mut self, at: usize) -> Done<Value> {
        if let Some(Some(handle)) = self.prelude_strings.get(at) {
            return Ok(Value::Ref(*handle));
        }
        let text = prelude().compiled.strings.get(at).map_or("", AsRef::as_ref);
        let handle = self.heap.alloc(Cell::Str(text.into())).map_err(full)?;
        if self.prelude_strings.len() <= at {
            self.prelude_strings.resize(at + 1, None);
        }
        if let Some(slot) = self.prelude_strings.get_mut(at) {
            *slot = Some(handle);
        }
        Ok(Value::Ref(handle))
    }

    pub(crate) fn error(&mut self, name: &str, message: &str) -> Done<Value> {
        let pos = self.pos();
        let name = self.string(name)?;
        let message = self.string(message)?;
        self.alloc(Cell::Object(vec![
            ("name".into(), name),
            ("message".into(), message),
            ("line".into(), Value::Number(pos.line.into())),
            ("column".into(), Value::Number(pos.column.into())),
        ]))
    }

    pub(crate) fn uncaught(&self, value: Value, pos: Pos) -> ScriptError {
        let get = |key| self.heap.get_field(value.handle()?, key);
        let field = |key| Some(self.str(get(key)?)?.to_owned());
        let number = |key| match get(key)? {
            Value::Number(x) => u32::try_from(index(x)?).ok(),
            _ => None,
        };
        let (code, method) = (field("code"), field("method"));
        let (line, column) = match (&code, number("line"), number("column")) {
            (Some(_), Some(line), Some(column)) => (line, column),
            _ => (pos.line, pos.column),
        };
        let named = field("name").zip(field("message"));
        let (name, message) = named.unwrap_or_else(|| {
            let text = match self.cell(value) {
                Some(Cell::Array(_) | Cell::Object(_)) => self.json_text(value),
                _ => self.text(value),
            };
            let text = text.unwrap_or_else(|_| "a value was thrown".into());
            ("Error".into(), text)
        });
        ScriptError {
            name,
            message,
            line,
            column,
            code,
            method,
        }
    }

    pub(crate) fn cell(&self, value: Value) -> Option<&Cell> {
        match value {
            Value::Ref(h) => self.heap.get(h),
            _ => None,
        }
    }

    pub(crate) fn str(&self, value: Value) -> Option<&str> {
        match self.cell(value) {
            Some(Cell::Str(s)) => Some(s),
            _ => None,
        }
    }

    pub(crate) fn str_info(&self, value: Value) -> Option<(&str, usize)> {
        match value {
            Value::Ref(h) => self.heap.str_info(h),
            _ => None,
        }
    }

    pub(crate) fn kind(&self, value: Value) -> &'static str {
        match (value, self.cell(value)) {
            (Value::Undefined, _) => "undefined",
            (Value::Null, _) => "null",
            (Value::Bool(_), _) => "boolean",
            (Value::Number(_), _) => "number",
            (_, Some(Cell::Str(_))) => "string",
            (_, Some(Cell::Array(_))) => "array",
            (_, Some(Cell::Closure { .. })) | (Value::Method(..), _) => "function",
            (Value::Native(b), _) => builtins::kind(b),
            (_, Some(Cell::HostPath(_))) => "function",
            _ => "object",
        }
    }

    pub(crate) fn a(&self, value: Value) -> String {
        match self.kind(value) {
            kind @ ("undefined" | "null") => kind.into(),
            kind @ ("array" | "object") => format!("an {kind}"),
            kind => format!("a {kind}"),
        }
    }

    pub(crate) fn truthy(&self, value: Value) -> bool {
        match value {
            Value::Undefined | Value::Null => false,
            Value::Bool(b) => b,
            Value::Number(x) => x != 0.0 && !x.is_nan(),
            Value::Ref(_) => self.str(value).is_none_or(|s| !s.is_empty()),
            Value::Native(_) | Value::Method(..) => true,
        }
    }

    pub(crate) fn same(&self, a: Value, b: Value) -> bool {
        match (self.str(a), self.str(b)) {
            (Some(x), Some(y)) => x == y,
            _ => a == b,
        }
    }

    pub(crate) fn write_text(&self, out: &mut String, value: Value) -> Done {
        match value {
            Value::Undefined => out.push_str("undefined"),
            Value::Null => out.push_str("null"),
            Value::Bool(true) => out.push_str("true"),
            Value::Bool(false) => out.push_str("false"),
            Value::Number(x) => {
                write_number(out, x).ok();
            }
            Value::Ref(_) | Value::Native(_) | Value::Method(..) => {
                if let Some(s) = self.str(value) {
                    out.push_str(s);
                } else {
                    let style = json::Style::default();
                    let size = self.json_size(value, style)?;
                    let bytes = out.len().saturating_add(size);
                    if bytes > self.limits.memory.saturating_sub(self.heap.bytes()) {
                        self.room(bytes)?;
                    }
                    out.reserve(size);
                    self.put_json(out, value, style)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn text(&self, value: Value) -> Done<String> {
        let mut out = String::new();
        self.write_text(&mut out, value)?;
        Ok(out)
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().unwrap_or(Value::Undefined)
    }

    fn peek(&self, depth: usize) -> Value {
        let at = self.stack.len().checked_sub(depth + 1);
        let v = at.and_then(|at| self.stack.get(at)).copied();
        v.unwrap_or(Value::Undefined)
    }

    pub(crate) fn replace(&mut self, popped: usize, value: Value) {
        self.stack.truncate(self.stack.len().saturating_sub(popped));
        self.stack.push(value);
    }

    fn frame(&mut self) -> Done<&mut Frame> {
        self.frames
            .last_mut()
            .ok_or_else(|| lost("the machine has no frame"))
    }

    fn env(&self, hops: u32) -> Done<Handle> {
        let mut env = self.frames.last().and_then(|f| f.env);
        for _ in 0..hops {
            env = match env.and_then(|h| self.heap.get(h)) {
                Some(Cell::Scope { parent, .. }) => *parent,
                _ => None,
            };
        }
        env.ok_or_else(|| lost("a scope is missing"))
    }

    fn name(&self, at: u32) -> Option<&Arc<str>> {
        let code = self.frames.last().map_or(0, |f| f.code);
        string_for(&self.program, code, at)
    }

    fn name_str(&self, at: u32) -> &str {
        self.name(at).map_or("", AsRef::as_ref)
    }

    fn name_arc(&self, at: u32) -> Arc<str> {
        self.name(at).map_or_else(|| "".into(), Arc::clone)
    }

    fn exec_slow(&mut self, op: Op) -> Done {
        match op {
            Op::Str(at) => {
                let s = self.prelude_str(ix(at))?;
                self.stack.push(s);
            }
            Op::Dup2 => {
                let (a, b) = (self.peek(1), self.peek(0));
                self.stack.extend([a, b]);
            }
            Op::Nip => {
                let top = self.pop();
                self.replace(1, top);
            }
            Op::Native(b) => self.stack.push(Value::Native(b)),
            Op::Await => self.await_value(self.peek(0))?,
            _ => self.scope_op(op)?,
        }
        Ok(())
    }

    fn scope_op(&mut self, op: Op) -> Done {
        match op {
            Op::Load(hops, slot) => {
                let env = self.env(hops)?;
                let v = match self.heap.get(env) {
                    Some(Cell::Scope { slots, .. }) => slots.get(ix(slot)).copied(),
                    _ => None,
                };
                self.stack.push(v.unwrap_or(Value::Undefined));
            }
            Op::Store(hops, slot) => {
                let env = self.env(hops)?;
                let v = self.pop();
                if let Some(Cell::Scope { slots, .. }) = self.heap.cell_mut(env)
                    && let Some(at) = slots.get_mut(ix(slot))
                {
                    *at = v;
                }
            }
            Op::Global(at) => {
                let name = self.name_str(at);
                return Err(Flow::Error(
                    "ReferenceError",
                    format!("{name} is not defined{}", builtins::hint(name)),
                ));
            }
            Op::ConstSet(at) => {
                return type_error(format!(
                    "{} is a constant: declare it with let to assign to it",
                    self.name_str(at)
                ));
            }
            Op::Enter(slots) => {
                let parent = self.frames.last().and_then(|f| f.env);
                let scope = self.heap.alloc(Cell::Scope {
                    parent,
                    slots: vec![Value::Undefined; ix(slots)],
                });
                self.frame()?.env = Some(scope.map_err(full)?);
            }
            Op::Leave => {
                let env = self.env(1).ok();
                self.frame()?.env = env;
            }
            Op::Renew => {
                let env = self.env(0)?;
                let copy = self.heap.get(env).cloned();
                let copy = copy.ok_or_else(|| lost("a scope is missing"))?;
                let copy = self.heap.alloc(copy).map_err(full)?;
                self.frame()?.env = Some(copy);
            }
            Op::Closure(function) => {
                let scope = self.frames.last().and_then(|f| f.env);
                let offset = if self.in_prelude() {
                    self.program.code.len()
                } else {
                    0
                };
                let closure = self.alloc(Cell::Closure {
                    function: ix(function) + offset,
                    scope,
                })?;
                self.stack.push(closure);
            }
            _ => self.flow_op(op)?,
        }
        Ok(())
    }

    fn flow_op(&mut self, op: Op) -> Done {
        match op {
            Op::IfSome(to) | Op::IfDefined(to) => {
                let v = self.pop();
                if v != Value::Undefined && (op == Op::IfDefined(to) || v != Value::Null) {
                    self.frame()?.pc = ix(to);
                }
            }
            Op::Opt(to) => {
                if matches!(self.peek(0), Value::Undefined | Value::Null) {
                    self.replace(1, Value::Undefined);
                    self.frame()?.pc = ix(to);
                }
            }
            Op::Not => {
                let v = self.pop();
                self.stack.push(Value::Bool(!self.truthy(v)));
            }
            Op::Neg | Op::Plus | Op::Inc(_) => {
                let Value::Number(x) = self.peek(0) else {
                    return type_error(format!(
                        "{} is not a number: no implicit conversion here, use Number(x)",
                        self.kind(self.peek(0))
                    ));
                };
                self.replace(1, Value::Number(if op == Op::Neg { -x } else { x }));
            }
            Op::Typeof => {
                let kind = match self.kind(self.peek(0)) {
                    "null" | "array" => "object",
                    kind => kind,
                };
                let s = self.string(kind)?;
                self.replace(1, s);
            }
            Op::NullCheck(ne) => {
                let v = self.pop();
                self.stack.push(Value::Bool(
                    matches!(v, Value::Undefined | Value::Null) != ne,
                ));
            }
            Op::Binary(op) => {
                let v = self.binary(op, self.peek(1), self.peek(0))?;
                self.replace(2, v);
            }
            _ => self.object_op(op)?,
        }
        Ok(())
    }

    fn object_op(&mut self, op: Op) -> Done {
        match op {
            Op::Get(at) => {
                let target = self.peek(0);
                let v = if let Some(base) = self.host_path(target) {
                    let name = self.name_str(at);
                    let path: Box<str> = if base.is_empty() {
                        name.into()
                    } else {
                        format!("{base}.{name}").into()
                    };
                    self.alloc(Cell::HostPath(path))?
                } else {
                    self.get(target, self.name_str(at))?
                };
                self.replace(1, v);
            }
            Op::GetIndex => {
                let (object, key) = (self.peek(1), self.peek(0));
                let v = self.get_key(object, key)?;
                self.replace(2, v);
            }
            Op::Set(at) => {
                let (object, v) = (self.peek(1), self.peek(0));
                self.set(object, &self.name_arc(at), v)?;
                self.replace(2, v);
            }
            Op::SetIndex => {
                let (object, key, v) = (self.peek(2), self.peek(1), self.peek(0));
                if let (Value::Number(x), Some(Cell::Array(_))) = (key, self.cell(object)) {
                    self.set_index(object, x, v)?;
                } else {
                    let key = self.key(key)?;
                    self.set(object, &key, v)?;
                }
                self.replace(3, v);
            }
            Op::NewArray => {
                let array = self.alloc(Cell::Array(Vec::new()))?;
                self.stack.push(array);
            }
            Op::Append => {
                let (array, v) = (self.peek(1), self.peek(0));
                if let Value::Ref(array) = array {
                    self.heap.push(array, v).map_err(full)?;
                }
                self.pop();
            }
            Op::Spread => {
                let (array, v) = (self.peek(1), self.peek(0));
                let items = self.items(v)?;
                if let Value::Ref(array) = array {
                    self.heap.extend(array, &items).map_err(full)?;
                }
                self.pop();
            }
            Op::NewObject => {
                let object = self.alloc(Cell::Object(Vec::new()))?;
                self.stack.push(object);
            }
            Op::Field(at) => {
                let (object, v) = (self.peek(1), self.peek(0));
                self.field(object, &self.name_arc(at), v)?;
                self.pop();
            }
            Op::FieldIndex => {
                let (object, key, v) = (self.peek(2), self.peek(1), self.peek(0));
                let key = self.key(key)?;
                self.field(object, &key, v)?;
                self.replace(3, object);
            }
            Op::SpreadObject => {
                let (object, from) = (self.peek(1), self.peek(0));
                let fields = match self.cell(from) {
                    Some(Cell::Object(fields)) => fields.clone(),
                    _ if matches!(from, Value::Undefined | Value::Null) => Vec::new(),
                    _ => {
                        return type_error(format!(
                            "...{} in an object: spread an object",
                            self.a(from)
                        ));
                    }
                };
                for (key, v) in fields {
                    self.field(object, &key, v)?;
                }
                self.pop();
            }
            _ => self.control_op(op)?,
        }
        Ok(())
    }

    fn control_op(&mut self, op: Op) -> Done {
        match op {
            Op::Call(argc) => self.call_from_stack(ix(argc))?,
            Op::CallSpread => {
                let at = self.stack.len().saturating_sub(2);
                let args = match self.cell(self.peek(0)) {
                    Some(Cell::Array(items)) => items.clone(),
                    _ => Vec::new(),
                };
                self.call(at, &args)?;
            }
            Op::Throw => {
                let v = self.peek(0);
                return Err(Flow::Throw(v));
            }
            Op::Try(to) => {
                let frame = self.frames.len().saturating_sub(1);
                let env = self.frames.last().and_then(|f| f.env);
                self.handlers.push(Handler {
                    frame,
                    pc: ix(to),
                    stack: self.stack.len(),
                    env,
                });
            }
            Op::EndTry => {
                self.handlers.pop();
            }
            _ => self.build_op(op)?,
        }
        Ok(())
    }

    fn call_from_stack(&mut self, argc: usize) -> Done {
        let at = self.stack.len().saturating_sub(argc + 1);
        if argc <= 8 {
            let mut buf = [Value::Undefined; 8];
            let src = self.stack.get(at + 1..).unwrap_or_default();
            let n = src.len().min(argc);
            if let (Some(dst), Some(slice)) = (buf.get_mut(..n), src.get(..n)) {
                dst.copy_from_slice(slice);
            }
            return self.call(at, buf.get(..n).unwrap_or_default());
        }
        let values = self
            .stack
            .get(at + 1..)
            .map(<[Value]>::to_vec)
            .unwrap_or_default();
        self.call(at, &values)
    }

    fn build_op(&mut self, op: Op) -> Done {
        match op {
            Op::Template(parts) => {
                let parts = ix(parts);
                let mut out = String::new();
                for depth in (0..parts).rev() {
                    self.write_text(&mut out, self.peek(depth))?;
                }
                let s = self.string(out)?;
                self.replace(parts, s);
            }
            Op::Iter => {
                let v = self.peek(0);
                if !matches!(self.cell(v), Some(Cell::Array(_) | Cell::Str(_))) {
                    return type_error(format!(
                        "for … of {}: it takes an array or a string (Object.keys(o) for an object's keys)",
                        self.a(v)
                    ));
                }
                self.stack.push(Value::Number(0.0));
            }
            Op::Next(exit) => self.next(exit)?,
            Op::Destructure(array) => {
                let from = self.peek(0);
                if array && !matches!(self.cell(from), Some(Cell::Array(_) | Cell::Str(_))) {
                    return type_error(format!("[…] destructures an array, not {}", self.a(from)));
                }
                if matches!(from, Value::Undefined | Value::Null) {
                    return type_error(format!("{{…}} cannot destructure {}", self.a(from)));
                }
            }
            Op::Item(at) => {
                let from = self.peek(0);
                let v = self.element(from, ix(at))?.unwrap_or(Value::Undefined);
                self.stack.push(v);
            }
            Op::RestArray(start) => {
                let items = self.items(self.peek(0))?;
                let rest = self.alloc(Cell::Array(
                    items.get(ix(start)..).unwrap_or_default().to_vec(),
                ))?;
                self.stack.push(rest);
            }
            Op::RestObject(keys) => {
                let keys = ix(keys);
                let mut skip = Vec::with_capacity(keys);
                for depth in 0..keys {
                    skip.push(self.key(self.peek(depth))?);
                }
                let from = self.peek(keys);
                let fields = match self.cell(from) {
                    Some(Cell::Object(fields)) => fields
                        .iter()
                        .filter(|(k, _)| !skip.iter().any(|s| **s == **k))
                        .cloned()
                        .collect(),
                    _ => Vec::new(),
                };
                let rest = self.alloc(Cell::Object(fields))?;
                self.replace(keys + 1, rest);
            }
            Op::NewError(argc) => {
                let argc = ix(argc);
                let message = match argc {
                    0 => String::new(),
                    _ => match self.peek(argc - 1) {
                        Value::Undefined => String::new(),
                        v => self.text(v)?,
                    },
                };
                let error = self.error("Error", &message)?;
                self.replace(argc, error);
            }
            _ => {}
        }
        Ok(())
    }

    fn next(&mut self, exit: u32) -> Done {
        let Value::Number(at) = self.peek(0) else {
            return type_error("for … of lost its place");
        };
        let offset = index(at).unwrap_or(usize::MAX);
        let next = match self.cell(self.peek(1)) {
            Some(Cell::Array(items)) => items.get(offset).map(|v| (Ok(*v), 1)),
            Some(Cell::Str(s)) => s
                .get(offset..)
                .and_then(|rest| rest.chars().next())
                .map(|c| (Err(c), c.len_utf8())),
            _ => None,
        };
        let Some((item, width)) = next else {
            self.stack.truncate(self.stack.len().saturating_sub(2));
            self.frame()?.pc = ix(exit);
            return Ok(());
        };
        let v = match item {
            Ok(v) => v,
            Err(c) => self.string(String::from(c))?,
        };
        self.replace(
            1,
            Value::Number(at + f64::from(u32::try_from(width).unwrap_or(1))),
        );
        self.stack.push(v);
        Ok(())
    }

    fn call(&mut self, at: usize, args: &[Value]) -> Done {
        let callee = self.stack.get(at).copied().unwrap_or(Value::Undefined);
        let (function, scope) = match (callee, self.cell(callee)) {
            (_, Some(&Cell::Closure { function, scope })) => (function, scope),
            (_, Some(Cell::HostPath(path))) => {
                let path = path.clone();
                return self.host_call(&path, at, args);
            }
            (Value::Native(b), _) => return self.native(b, Value::Undefined, at, args),
            (Value::Method(b, this), _) => return self.native(b, Value::Ref(this), at, args),
            _ => return type_error(format!("{} is not a function", self.kind(callee))),
        };
        self.invoke(function, scope, at, args)
    }

    pub(crate) fn invoke(
        &mut self,
        function: usize,
        scope: Option<Handle>,
        at: usize,
        args: &[Value],
    ) -> Done {
        if self.code(function).is_some_and(|c| c.is_async) {
            return self.spawn(function, scope, at, args);
        }
        self.enter(function, scope, at, args)
    }

    fn native(&mut self, b: Builtin, this: Value, at: usize, args: &[Value]) -> Done {
        if b.id == BuiltinId::ArrayFrom {
            return self.array_from_call(at, args);
        }
        if b.id == BuiltinId::ArrSort
            && args.first().copied().unwrap_or(Value::Undefined) == Value::Undefined
            && let Some(v) = self.try_native_sort(this)?
        {
            self.replace(self.stack.len().saturating_sub(at), v);
            return Ok(());
        }
        if let Some(function) = prelude().for_builtin(b.id) {
            let lead: &[Value] = match b.id {
                BuiltinId::PromiseAllSettled => &[],
                BuiltinId::PromiseCatch => &[this, Value::Undefined],
                _ => &[this],
            };
            let total = lead.len() + args.len();
            if total <= 8 {
                let mut buf = [Value::Undefined; 8];
                if let Some(head) = buf.get_mut(..lead.len()) {
                    head.copy_from_slice(lead);
                }
                if let Some(tail) = buf.get_mut(lead.len()..total) {
                    tail.copy_from_slice(args);
                }
                let slice = buf.get(..total).unwrap_or_default();
                return self.invoke(self.program.code.len() + function, None, at, slice);
            }
            let mut all = Vec::with_capacity(total);
            all.extend_from_slice(lead);
            all.extend_from_slice(args);
            return self.invoke(self.program.code.len() + function, None, at, &all);
        }
        let v = self.builtin(b.id, this, args)?;
        self.replace(self.stack.len().saturating_sub(at), v);
        Ok(())
    }

    pub(crate) fn enter(
        &mut self,
        function: usize,
        scope: Option<Handle>,
        at: usize,
        args: &[Value],
    ) -> Done {
        let (params, rest, locals) = self
            .code(function)
            .map_or((0, false, 0), |c| (c.params, c.rest, c.locals));
        if self.frames.len() >= self.limits.depth {
            return Err(Flow::Limit(Limit::Depth));
        }
        let extra = if rest {
            let extra = args.get(params..).unwrap_or_default().to_vec();
            Some(self.alloc(Cell::Array(extra))?)
        } else {
            None
        };
        let base = at + 1;
        self.stack.truncate(base);
        self.stack.extend(args.iter().take(params).copied());
        self.stack.resize(base + params, Value::Undefined);
        self.stack.extend(extra);
        self.stack.resize(base + locals, Value::Undefined);
        self.frames.push(Frame {
            code: function,
            pc: 0,
            base,
            env: scope,
        });
        Ok(())
    }

    fn binary(&mut self, op: Binary, a: Value, b: Value) -> Done<Value> {
        let (x, y) = (self.str(a), self.str(b));
        match (op, x.zip(y)) {
            (Binary::Eq, _) => return Ok(Value::Bool(self.same(a, b))),
            (Binary::Ne, _) => return Ok(Value::Bool(!self.same(a, b))),
            (Binary::Lt, Some((x, y))) => return Ok(Value::Bool(x < y)),
            (Binary::Le, Some((x, y))) => return Ok(Value::Bool(x <= y)),
            (Binary::Gt, Some((x, y))) => return Ok(Value::Bool(x > y)),
            (Binary::Ge, Some((x, y))) => return Ok(Value::Bool(x >= y)),
            (Binary::Add, _) if x.or(y).is_some() => {
                let mut joined = String::new();
                self.write_text(&mut joined, a)?;
                self.write_text(&mut joined, b)?;
                return self.string(joined);
            }
            (_, Some(_)) => {
                return type_error(format!(
                    "{} between strings: convert with Number(x)",
                    symbol(op)
                ));
            }
            _ => {}
        }
        type_error(format!(
            "{} between {} and {}: no implicit conversion here, use String(x) or Number(x)",
            symbol(op),
            self.a(a),
            self.a(b)
        ))
    }

    pub(crate) fn key(&self, key: Value) -> Done<Arc<str>> {
        match key {
            Value::Number(x) => Ok(number_text(x).into()),
            _ => match self.str(key) {
                Some(s) => Ok(s.into()),
                None => type_error(format!(
                    "{} is not a key: use a string or a number",
                    self.a(key)
                )),
            },
        }
    }

    fn get_key(&mut self, object: Value, key: Value) -> Done<Value> {
        if let (Value::Number(x), Some(Cell::Array(_) | Cell::Str(_))) = (key, self.cell(object)) {
            return Ok(self
                .element(object, index(x).unwrap_or(usize::MAX))?
                .unwrap_or(Value::Undefined));
        }
        let key = self.key(key)?;
        self.get(object, &key)
    }

    pub(crate) fn get(&self, object: Value, name: &str) -> Done<Value> {
        if let Value::Native(b) = object {
            return Ok(builtins::member(b, name));
        }
        if let Value::Ref(h) = object {
            return Ok(match self.heap.get(h) {
                Some(Cell::Object(_)) => self.heap.get_field(h, name).unwrap_or(Value::Undefined),
                Some(Cell::Array(items)) if name == "length" => count(items.len()),
                Some(Cell::Str(_)) if name == "length" => {
                    count(self.heap.str_info(h).map_or(0, |(_, len)| len))
                }
                Some(Cell::Array(items)) => match name.parse::<usize>() {
                    Ok(at) => items.get(at).copied().unwrap_or(Value::Undefined),
                    Err(_) => builtins::method(&[Group::Arr, Group::Prelude], name, h),
                },
                Some(Cell::Str(_)) => builtins::method(&[Group::Str], name, h),
                Some(Cell::Promise { .. }) => builtins::method(&[Group::Then], name, h),
                _ => Value::Undefined,
            });
        }
        if matches!(object, Value::Undefined | Value::Null) {
            return type_error(format!(
                "cannot read .{name} of {}: guard it with ?.",
                self.kind(object)
            ));
        }
        Ok(Value::Undefined)
    }

    fn set(&mut self, object: Value, name: &Arc<str>, v: Value) -> Done {
        match self.cell(object) {
            Some(Cell::Object(_)) => self.field(object, name, v),
            Some(_) => type_error(format!("cannot set .{name} on {}", self.a(object))),
            None => type_error(format!("cannot set .{name} on {}", self.kind(object))),
        }
    }

    fn set_index(&mut self, object: Value, x: f64, v: Value) -> Done {
        let (Value::Ref(handle), Some(Cell::Array(items))) = (object, self.cell(object)) else {
            return Ok(());
        };
        let len = items.len();
        if index(x) == Some(len) {
            return self.heap.push(handle, v).map(drop).map_err(full);
        }
        Err(Flow::Error(
            "RangeError",
            format!(
                "index {} of an array of {len}: set one that exists, or the one at its length",
                number_text(x)
            ),
        ))
    }

    pub(crate) fn field(&mut self, object: Value, key: &Arc<str>, v: Value) -> Done {
        if let Value::Ref(handle) = object {
            self.heap.set_field(handle, key, v).map_err(full)?;
        }
        Ok(())
    }

    pub(crate) fn element(&mut self, from: Value, at: usize) -> Done<Option<Value>> {
        if let Some(Cell::Array(items)) = self.cell(from) {
            return Ok(items.get(at).copied());
        }
        if let Some((s, len)) = self.str_info(from) {
            let c: Option<Box<str>> = builtins::char_at(s, len, at).map(Into::into);
            return c.map(|c| self.string(c)).transpose();
        }
        Ok(None)
    }

    pub(crate) fn items(&mut self, from: Value) -> Done<Vec<Value>> {
        match self.cell(from) {
            Some(Cell::Array(items)) => Ok(items.clone()),
            Some(Cell::Str(s)) => {
                let chars: Vec<Box<str>> = s.chars().map(|c| String::from(c).into()).collect();
                chars.into_iter().map(|c| self.string(c)).collect()
            }
            _ => type_error(format!("...{}: spread an array or a string", self.a(from))),
        }
    }
}

fn symbol(op: Binary) -> &'static str {
    match op {
        Binary::Add => "+",
        Binary::Sub => "-",
        Binary::Mul => "*",
        Binary::Div => "/",
        Binary::Rem => "%",
        Binary::Pow => "**",
        Binary::Eq => "===",
        Binary::Ne => "!==",
        Binary::Lt => "<",
        Binary::Le => "<=",
        Binary::Gt => ">",
        Binary::Ge => ">=",
    }
}
