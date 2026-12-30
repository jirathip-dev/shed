use std::sync::LazyLock;

use crate::Host;
use crate::ast::Stmt;
use crate::compile::{Compiled, Compiler, Op};
use crate::value::{Builtin, Cell, Handle, SLOT, Value};
use crate::vm::{Done, Flow, Limit, Run, full, magnitude, type_error};

mod array;
pub(crate) mod string;

pub(crate) use string::char_at;

macro_rules! builtins {
    ($($group:ident $prefix:literal { $($id:ident $name:literal),* })*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum BuiltinId { $($($id,)*)* }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Group { $($group,)* }

        impl BuiltinId {
            fn group(self) -> Group {
                match self { $($(Self::$id)|* => Group::$group,)* }
            }

            pub(crate) fn name(self) -> &'static str {
                match self { $($(Self::$id => concat!($prefix, $name),)*)* }
            }
        }

        fn find(group: Group, name: &str) -> Option<BuiltinId> {
            match group {
                $(Group::$group => match name {
                    $($name => Some(BuiltinId::$id),)*
                    _ => None,
                },)*
            }
        }
    };
}

builtins! {
    Global "" {
        Console "console", Json "JSON", Math "Math", Object "Object", Array "Array", String "String",
        Number "Number", Boolean "Boolean", Error "Error", ParseInt "parseInt", ParseFloat "parseFloat",
        IsNaN "isNaN", Promise "Promise", Shed "shed"
    }
    Console "console." { ConsoleLog "log" }
    Json "JSON." { JsonParse "parse", JsonStringify "stringify" }
    Math "Math." {
        MathMin "min", MathMax "max", MathFloor "floor", MathCeil "ceil", MathRound "round", MathTrunc "trunc",
        MathAbs "abs", MathSign "sign", MathSqrt "sqrt", MathPow "pow", MathLog "log", MathLog2 "log2",
        MathLog10 "log10", MathExp "exp", MathImul "imul", MathClz32 "clz32"
    }
    Object "Object." {
        ObjectKeys "keys", ObjectValues "values", ObjectEntries "entries", ObjectFromEntries "fromEntries",
        ObjectAssign "assign", ObjectHasOwn "hasOwn"
    }
    Array "Array." { ArrayIsArray "isArray", ArrayFrom "from" }
    String "String." { StringFromBytes "fromBytes" }
    Number "Number." { NumberIsInteger "isInteger", NumberIsFinite "isFinite", NumberIsNaN "isNaN" }
    Promise "Promise." {
        PromiseAll "all", PromiseAllSettled "allSettled", PromiseRace "race", PromiseResolve "resolve",
        PromiseReject "reject"
    }
    Then "." { PromiseThen "then", PromiseCatch "catch" }
    Str "." {
        StrAt "at", StrCharAt "charAt", StrSlice "slice", StrSubstring "substring", StrSplit "split",
        StrTrim "trim", StrTrimStart "trimStart", StrTrimEnd "trimEnd", StrStartsWith "startsWith",
        StrEndsWith "endsWith", StrIncludes "includes", StrIndexOf "indexOf", StrLastIndexOf "lastIndexOf",
        StrToLowerCase "toLowerCase", StrToUpperCase "toUpperCase", StrReplace "replace",
        StrReplaceAll "replaceAll", StrPadStart "padStart", StrPadEnd "padEnd", StrRepeat "repeat",
        StrConcat "concat", StrLocaleCompare "localeCompare", StrMatches "matches", StrToBytes "toBytes"
    }
    Arr "." {
        ArrAt "at", ArrPush "push", ArrPop "pop", ArrShift "shift", ArrUnshift "unshift", ArrSlice "slice",
        ArrConcat "concat", ArrJoin "join", ArrIncludes "includes", ArrIndexOf "indexOf",
        ArrLastIndexOf "lastIndexOf", ArrReverse "reverse", ArrToReversed "toReversed", ArrFill "fill",
        ArrFlat "flat", ArrEntries "entries"
    }
    Prelude "." {
        ArrMap "map", ArrFilter "filter", ArrForEach "forEach", ArrFind "find", ArrFindIndex "findIndex",
        ArrFindLast "findLast", ArrFindLastIndex "findLastIndex", ArrSome "some", ArrEvery "every",
        ArrReduce "reduce", ArrFlatMap "flatMap", ArrSort "sort"
    }
}

pub(crate) fn global(name: &str) -> Option<Builtin> {
    find(Group::Global, name).map(|id| Builtin { id })
}

pub(crate) fn member(owner: Builtin, name: &str) -> Value {
    let group = match owner.id {
        BuiltinId::Console => Group::Console,
        BuiltinId::Json => Group::Json,
        BuiltinId::Math => Group::Math,
        BuiltinId::Object => Group::Object,
        BuiltinId::Array => Group::Array,
        BuiltinId::String => Group::String,
        BuiltinId::Number => Group::Number,
        BuiltinId::Promise => Group::Promise,
        _ => return Value::Undefined,
    };
    let name = match (group, name) {
        (Group::Console, "info" | "warn" | "error" | "debug") => "log",
        (Group::Number, "MAX_SAFE_INTEGER") => return Value::Number(9_007_199_254_740_991.0),
        (Group::Number, "MIN_SAFE_INTEGER") => return Value::Number(-9_007_199_254_740_991.0),
        (Group::Math, "PI") => return Value::Number(std::f64::consts::PI),
        _ => name,
    };
    find(group, name).map_or(Value::Undefined, |id| Value::Native(Builtin { id }))
}

pub(crate) fn method(groups: &[Group], name: &str, this: Handle) -> Value {
    let id = groups.iter().find_map(|group| find(*group, name));
    id.map_or(Value::Undefined, |id| Value::Method(Builtin { id }, this))
}

pub(crate) fn kind(builtin: Builtin) -> &'static str {
    match builtin.id {
        BuiltinId::Console | BuiltinId::Json | BuiltinId::Math | BuiltinId::Shed => "object",
        _ => "function",
    }
}

pub(crate) fn hint(name: &str) -> &'static str {
    match name {
        "require" | "process" | "Buffer" | "globalThis" | "eval" | "Function" => {
            ": a script reaches the outside only through shed.<method>(params)"
        }
        "fetch" => ": a script has no network; shed.exec runs a command",
        "setTimeout" | "setInterval" | "Date" => {
            ": a script has no clock; shed.wait waits on a terminal"
        }
        "RegExp" => ": use text.matches(pattern)",
        _ => "",
    }
}

#[derive(Default)]
pub(crate) struct Prelude {
    pub(crate) compiled: Compiled,
    fns: Vec<(BuiltinId, usize)>,
}

impl Prelude {
    pub(crate) fn for_builtin(&self, id: BuiltinId) -> Option<usize> {
        let id = match id {
            BuiltinId::PromiseCatch => BuiltinId::PromiseThen,
            BuiltinId::PromiseAllSettled | BuiltinId::PromiseThen | BuiltinId::ArrayFrom => id,
            _ if id.group() == Group::Prelude => id,
            _ => return None,
        };
        let found = self.fns.iter().find(|(of, _)| *of == id);
        found.map(|(_, at)| *at)
    }
}

static PRELUDE: LazyLock<Prelude> = LazyLock::new(|| {
    let compile = || {
        let script = crate::parse(include_str!("prelude.js")).ok()?;
        let compiled = Compiler::program(&script).ok()?;
        let main = &compiled.code.first()?.ops;
        if main.iter().any(|op| matches!(op, Op::Enter(_))) {
            return None;
        }
        let closures = main.iter().filter_map(|op| match op {
            Op::Closure(at) => usize::try_from(*at).ok(),
            _ => None,
        });
        let names = script.body.iter().filter_map(|s| match s {
            Stmt::Function(f) => f.name.as_deref(),
            _ => None,
        });
        let id = |name| match name {
            "fromMap" => Some(BuiltinId::ArrayFrom),
            "allSettled" => Some(BuiltinId::PromiseAllSettled),
            "then" => Some(BuiltinId::PromiseThen),
            _ => find(Group::Prelude, name),
        };
        let fns = names.zip(closures);
        let fns = fns.filter_map(|(name, at)| Some((id(name)?, at))).collect();
        Some(Prelude { compiled, fns })
    };
    compile().unwrap_or_default()
});

pub(crate) fn prelude() -> &'static Prelude {
    &PRELUDE
}

pub(crate) fn arg(args: &[Value], at: usize) -> Value {
    args.get(at).copied().unwrap_or(Value::Undefined)
}

fn int(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x.trunc() }
}

pub(crate) fn nth(x: f64, len: usize) -> Option<usize> {
    let x = int(x);
    crate::vm::index(if x < 0.0 { x + len_f(len) } else { x })
}

fn len_f(len: usize) -> f64 {
    f64::from(u32::try_from(len).unwrap_or(u32::MAX))
}

pub(crate) fn place(x: f64, len: usize) -> usize {
    let (x, len_f) = (int(x), len_f(len));
    let at = if x < 0.0 {
        (len_f + x).max(0.0)
    } else {
        x.min(len_f)
    };
    crate::vm::index(at).unwrap_or(len)
}

fn to_uint32(x: f64) -> u32 {
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    u32::try_from(magnitude(m)).unwrap_or(0)
}

impl<H: Host> Run<'_, H> {
    pub(crate) fn room(&self, bytes: usize) -> Done {
        self.heap.fits(bytes.saturating_add(32)).map_err(full)
    }

    pub(crate) fn touch(&mut self, units: usize) -> Done {
        let units = u64::try_from(units).unwrap_or(u64::MAX);
        self.steps = self.steps.saturating_add(units);
        if self.steps > self.limits.fuel {
            self.steps = self.limits.fuel;
            return Err(Flow::Limit(Limit::Fuel));
        }
        Ok(())
    }

    pub(crate) fn number(&self, args: &[Value], at: usize, default: f64, what: &str) -> Done<f64> {
        match arg(args, at) {
            Value::Undefined => Ok(default),
            Value::Number(x) => Ok(x),
            v => type_error(format!(
                "{what} takes a number, not {}: convert with Number(x)",
                self.a(v)
            )),
        }
    }

    pub(crate) fn str_arg<'a>(&'a self, args: &[Value], at: usize, what: &str) -> Done<&'a str> {
        let v = arg(args, at);
        self.str(v).ok_or_else(|| {
            Flow::Error(
                "TypeError",
                format!("{what} takes a string, not {}", self.a(v)),
            )
        })
    }

    pub(crate) fn builtin(&mut self, id: BuiltinId, this: Value, args: &[Value]) -> Done<Value> {
        match id.group() {
            Group::Console => self.log(args),
            Group::Json if id == BuiltinId::JsonParse => self.json_parse(args),
            Group::Json => self.json_stringify(args),
            Group::Math => self.math(id, args),
            Group::Str => self.string_method(id, this, args),
            Group::Arr => self.array_method(id, this, args),
            Group::Object => self.object_call(id, args),
            Group::Promise => self.promise_static(id, args),
            _ => self.global_or_static(id, args),
        }
    }

    fn log(&mut self, args: &[Value]) -> Done<Value> {
        let mut line = String::new();
        for (i, v) in args.iter().enumerate() {
            if i > 0 {
                line.push(' ');
            }
            self.write_text(&mut line, *v)?;
        }
        self.logged = self.logged.saturating_add(line.len());
        if self.logged > self.limits.logs {
            return Err(Flow::Limit(Limit::Logs));
        }
        self.logs.push(line);
        Ok(Value::Undefined)
    }

    fn global_or_static(&mut self, id: BuiltinId, args: &[Value]) -> Done<Value> {
        let v = arg(args, 0);
        Ok(match id {
            BuiltinId::String => {
                let text = self.text(v)?;
                self.string(text)?
            }
            BuiltinId::Number => Value::Number(self.to_number(v)),
            BuiltinId::Boolean => Value::Bool(self.truthy(v)),
            BuiltinId::IsNaN => Value::Bool(self.to_number(v).is_nan()),
            BuiltinId::Error => {
                let message = match v {
                    Value::Undefined => String::new(),
                    v => self.text(v)?,
                };
                self.error("Error", &message)?
            }
            BuiltinId::ParseInt => {
                let text = self.text(v)?;
                let radix = int(self.number(args, 1, 0.0, "parseInt's radix")?);
                Value::Number(parse_int(&text, radix.rem_euclid(4_294_967_296.0)))
            }
            BuiltinId::ParseFloat => {
                let text = self.text(v)?;
                Value::Number(parse_float(&text))
            }
            BuiltinId::NumberIsInteger => {
                Value::Bool(matches!(v, Value::Number(x) if x.is_finite() && x.fract() == 0.0))
            }
            BuiltinId::NumberIsFinite => {
                Value::Bool(matches!(v, Value::Number(x) if x.is_finite()))
            }
            BuiltinId::NumberIsNaN => Value::Bool(matches!(v, Value::Number(x) if x.is_nan())),
            BuiltinId::StringFromBytes => {
                let bytes = self.byte_values(v).ok_or_else(|| {
                    Flow::Error(
                        "TypeError",
                        "String.fromBytes takes an array of bytes, 0 to 255".into(),
                    )
                })?;
                self.room(bytes.len())?;
                self.touch(bytes.len() / 64)?;
                self.string(String::from_utf8_lossy(&bytes))?
            }
            BuiltinId::ArrayIsArray => Value::Bool(self.kind(v) == "array"),
            _ => return type_error(format!("{} is not a function", id.name())),
        })
    }

    pub(crate) fn array_from_call(&mut self, at: usize, args: &[Value]) -> Done {
        let v = arg(args, 0);
        let map_fn = arg(args, 1);
        if map_fn != Value::Undefined && self.kind(map_fn) != "function" {
            return type_error(format!("{} is not a function", self.kind(map_fn)));
        }
        let items = match self.cell(v) {
            Some(Cell::Array(_) | Cell::Str(_)) => {
                let items = self.items(v)?;
                self.touch(items.len())?;
                items
            }
            Some(Cell::Object(_)) => {
                let len = self.to_number(self.get(v, "length")?);
                let len = place(len.max(0.0), usize::MAX >> 1);
                self.room(len.saturating_mul(SLOT))?;
                self.touch(len)?;
                let mut out = Vec::with_capacity(len);
                if let Value::Ref(h) = v {
                    for i in 0..len {
                        let key = i.to_string();
                        out.push(self.heap.get_field(h, &key).unwrap_or(Value::Undefined));
                    }
                }
                out
            }
            _ => {
                return type_error(format!(
                    "Array.from takes an array, string, or array-like object, not {}",
                    self.a(v)
                ));
            }
        };
        let arr = self.alloc(Cell::Array(items))?;
        if map_fn != Value::Undefined
            && let Some(function) = prelude().for_builtin(BuiltinId::ArrayFrom)
        {
            return self.invoke(self.program_len() + function, None, at, &[arr, map_fn]);
        }
        self.replace(self.stack.len().saturating_sub(at), arr);
        Ok(())
    }

    pub(crate) fn to_number(&self, v: Value) -> f64 {
        match v {
            Value::Null => 0.0,
            Value::Bool(b) => f64::from(u8::from(b)),
            Value::Number(x) => x,
            _ => self.str(v).map_or(f64::NAN, |s| {
                let s = s.trim_matches(string::space);
                if s.is_empty() {
                    return 0.0;
                }
                match s.as_bytes().get(..2) {
                    Some([b'0', b'x' | b'X']) => parse_radix(s.get(2..).unwrap_or_default(), 16),
                    Some([b'0', b'o' | b'O']) => parse_radix(s.get(2..).unwrap_or_default(), 8),
                    Some([b'0', b'b' | b'B']) => parse_radix(s.get(2..).unwrap_or_default(), 2),
                    _ if s.trim_start_matches(['+', '-']) == "Infinity" => infinity(s),
                    _ if s
                        .bytes()
                        .any(|b| !matches!(b, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) =>
                    {
                        f64::NAN
                    }
                    _ => s.parse().unwrap_or(f64::NAN),
                }
            }),
        }
    }

    fn math(&self, id: BuiltinId, args: &[Value]) -> Done<Value> {
        let what = id.name();
        if matches!(id, BuiltinId::MathMin | BuiltinId::MathMax) {
            let is_min = id == BuiltinId::MathMin;
            if args.is_empty() {
                return Ok(Value::Number(if is_min {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                }));
            }
            let mut acc = self.number(args, 0, f64::NAN, what)?;
            for at in 1..args.len() {
                let b = self.number(args, at, f64::NAN, what)?;
                if acc.is_nan() || b.is_nan() {
                    acc = f64::NAN;
                } else if b.total_cmp(&acc).is_lt() == is_min {
                    acc = b;
                }
            }
            return Ok(Value::Number(acc));
        }
        let x = self.number(args, 0, f64::NAN, what)?;
        Ok(Value::Number(match id {
            BuiltinId::MathFloor => x.floor(),
            BuiltinId::MathCeil => x.ceil(),
            BuiltinId::MathRound => {
                let f = x.floor();
                let r = if x - f >= 0.5 { f + 1.0 } else { f };
                if r == 0.0 { r.copysign(x) } else { r }
            }
            BuiltinId::MathTrunc => x.trunc(),
            BuiltinId::MathAbs => x.abs(),
            BuiltinId::MathSign if x == 0.0 || x.is_nan() => x,
            BuiltinId::MathSign => x.signum(),
            BuiltinId::MathSqrt => x.sqrt(),
            BuiltinId::MathLog => x.ln(),
            BuiltinId::MathLog2 => x.log2(),
            BuiltinId::MathLog10 => x.log10(),
            BuiltinId::MathExp => x.exp(),
            BuiltinId::MathClz32 => f64::from(to_uint32(x).leading_zeros()),
            BuiltinId::MathImul => {
                let y = self.number(args, 1, f64::NAN, what)?;
                let a = i32::from_ne_bytes(to_uint32(x).to_ne_bytes());
                let b = i32::from_ne_bytes(to_uint32(y).to_ne_bytes());
                f64::from(a.wrapping_mul(b))
            }
            _ => {
                let y = self.number(args, 1, f64::NAN, what)?;
                if y.is_nan() || (x.abs().total_cmp(&1.0).is_eq() && y.is_infinite()) {
                    f64::NAN
                } else {
                    x.powf(y)
                }
            }
        }))
    }
}

fn infinity(signed: &str) -> f64 {
    if signed.starts_with('-') {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    }
}

fn parse_radix(digits: &str, radix: u32) -> f64 {
    if digits.is_empty() {
        return f64::NAN;
    }
    let mut out = 0.0;
    for c in digits.chars() {
        let Some(d) = c.to_digit(radix) else {
            return f64::NAN;
        };
        out = out * f64::from(radix) + f64::from(d);
    }
    out
}

fn parse_int(text: &str, radix: f64) -> f64 {
    let s = text.trim_start_matches(string::space);
    let (sign, s) = match s.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, s.strip_prefix('+').unwrap_or(s)),
    };
    let hex = s.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("0x"));
    let (radix, s) = match radix {
        0.0 if hex => (16, s.get(2..).unwrap_or_default()),
        0.0 => (10, s),
        16.0 if hex => (16, s.get(2..).unwrap_or_default()),
        r if (2.0..=36.0).contains(&r) => (
            crate::vm::index(r)
                .and_then(|r| u32::try_from(r).ok())
                .unwrap_or(10),
            s,
        ),
        _ => return f64::NAN,
    };
    let mut out = None;
    for digit in s.chars().map_while(|c| c.to_digit(radix)) {
        out = Some(out.unwrap_or(0.0) * f64::from(radix) + f64::from(digit));
    }
    out.map_or(f64::NAN, |x| sign * x)
}

fn parse_float(text: &str) -> f64 {
    let s = text.trim_start_matches(string::space);
    let body = s.trim_start_matches(['+', '-']);
    if body.starts_with("Infinity") {
        return infinity(s);
    }
    let mut end = s.len() - body.len().min(s.len());
    let digits = |from: usize| {
        s.get(from..).map_or(0, |r| {
            r.len() - r.trim_start_matches(|c: char| c.is_ascii_digit()).len()
        })
    };
    end += digits(end);
    if s.get(end..).is_some_and(|r| r.starts_with('.')) {
        end += 1 + digits(end + 1);
    }
    if s.get(end..).is_some_and(|r| r.starts_with(['e', 'E'])) {
        let sign = usize::from(s.get(end + 1..).is_some_and(|r| r.starts_with(['+', '-'])));
        let exp = digits(end + 1 + sign);
        if exp > 0 {
            end += 1 + sign + exp;
        }
    }
    s.get(..end)
        .and_then(|p| p.parse().ok())
        .unwrap_or(f64::NAN)
}
