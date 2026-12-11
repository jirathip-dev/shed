use std::sync::LazyLock;

use crate::Host;
use crate::ast::Stmt;
use crate::compile::{Compiled, Compiler, Op};
use crate::value::{Builtin, Cell, SLOT, Value};
use crate::vm::{Done, Flow, Limit, Run, full, type_error};

mod array;
mod string;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum BuiltinId {
    Console,
    Json,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    ParseInt,
    ParseFloat,
    IsNaN,
    Promise,
    Shed,
    ConsoleLog,
    JsonParse,
    JsonStringify,
    MathMin,
    MathMax,
    MathFloor,
    MathCeil,
    MathRound,
    MathTrunc,
    MathAbs,
    MathSign,
    MathSqrt,
    MathPow,
    MathLog,
    MathLog2,
    MathLog10,
    MathExp,
    MathImul,
    MathClz32,
    ObjectKeys,
    ObjectValues,
    ObjectEntries,
    ObjectFromEntries,
    ObjectAssign,
    ObjectHasOwn,
    ArrayIsArray,
    ArrayFrom,
    StringFromBytes,
    NumberIsInteger,
    NumberIsFinite,
    NumberIsNaN,
    PromiseAll,
    PromiseAllSettled,
    PromiseRace,
    PromiseResolve,
    PromiseReject,
    PromiseThen,
    PromiseCatch,
    StrAt,
    StrCharAt,
    StrSlice,
    StrSubstring,
    StrSplit,
    StrTrim,
    StrTrimStart,
    StrTrimEnd,
    StrStartsWith,
    StrEndsWith,
    StrIncludes,
    StrIndexOf,
    StrLastIndexOf,
    StrToLowerCase,
    StrToUpperCase,
    StrReplace,
    StrReplaceAll,
    StrPadStart,
    StrPadEnd,
    StrRepeat,
    StrConcat,
    StrLocaleCompare,
    StrMatches,
    StrToBytes,
    ArrAt,
    ArrPush,
    ArrPop,
    ArrShift,
    ArrUnshift,
    ArrSlice,
    ArrConcat,
    ArrJoin,
    ArrIncludes,
    ArrIndexOf,
    ArrLastIndexOf,
    ArrReverse,
    ArrToReversed,
    ArrFill,
    ArrFlat,
    ArrEntries,
    ArrMap,
    ArrFilter,
    ArrForEach,
    ArrFind,
    ArrFindIndex,
    ArrFindLast,
    ArrFindLastIndex,
    ArrSome,
    ArrEvery,
    ArrReduce,
    ArrFlatMap,
    ArrSort,
}

fn b(id: BuiltinId) -> Builtin {
    Builtin { id }
}

pub(crate) fn global(name: &str) -> Option<Builtin> {
    Some(b(match name {
        "console" => BuiltinId::Console,
        "JSON" => BuiltinId::Json,
        "Math" => BuiltinId::Math,
        "Object" => BuiltinId::Object,
        "Array" => BuiltinId::Array,
        "String" => BuiltinId::String,
        "Number" => BuiltinId::Number,
        "Boolean" => BuiltinId::Boolean,
        "Error" => BuiltinId::Error,
        "parseInt" => BuiltinId::ParseInt,
        "parseFloat" => BuiltinId::ParseFloat,
        "isNaN" => BuiltinId::IsNaN,
        "Promise" => BuiltinId::Promise,
        "shed" => BuiltinId::Shed,
        _ => return None,
    }))
}

pub(crate) fn member(owner: Builtin, name: &str) -> Value {
    match owner.id {
        BuiltinId::Console => match name {
            "log" | "info" | "warn" | "error" | "debug" => Value::Native(b(BuiltinId::ConsoleLog)),
            _ => Value::Undefined,
        },
        BuiltinId::Json => match name {
            "parse" => Value::Native(b(BuiltinId::JsonParse)),
            "stringify" => Value::Native(b(BuiltinId::JsonStringify)),
            _ => Value::Undefined,
        },
        BuiltinId::Math => math_member(name),
        BuiltinId::Object => match name {
            "keys" => Value::Native(b(BuiltinId::ObjectKeys)),
            "values" => Value::Native(b(BuiltinId::ObjectValues)),
            "entries" => Value::Native(b(BuiltinId::ObjectEntries)),
            "fromEntries" => Value::Native(b(BuiltinId::ObjectFromEntries)),
            "assign" => Value::Native(b(BuiltinId::ObjectAssign)),
            "hasOwn" => Value::Native(b(BuiltinId::ObjectHasOwn)),
            _ => Value::Undefined,
        },
        BuiltinId::Array => match name {
            "isArray" => Value::Native(b(BuiltinId::ArrayIsArray)),
            "from" => Value::Native(b(BuiltinId::ArrayFrom)),
            _ => Value::Undefined,
        },
        BuiltinId::String => match name {
            "fromBytes" => Value::Native(b(BuiltinId::StringFromBytes)),
            _ => Value::Undefined,
        },
        BuiltinId::Number => match name {
            "isInteger" => Value::Native(b(BuiltinId::NumberIsInteger)),
            "isFinite" => Value::Native(b(BuiltinId::NumberIsFinite)),
            "isNaN" => Value::Native(b(BuiltinId::NumberIsNaN)),
            "MAX_SAFE_INTEGER" => Value::Number(9_007_199_254_740_991.0),
            "MIN_SAFE_INTEGER" => Value::Number(-9_007_199_254_740_991.0),
            _ => Value::Undefined,
        },
        BuiltinId::Promise => match name {
            "all" => Value::Native(b(BuiltinId::PromiseAll)),
            "allSettled" => Value::Native(b(BuiltinId::PromiseAllSettled)),
            "race" => Value::Native(b(BuiltinId::PromiseRace)),
            "resolve" => Value::Native(b(BuiltinId::PromiseResolve)),
            "reject" => Value::Native(b(BuiltinId::PromiseReject)),
            _ => Value::Undefined,
        },
        _ => Value::Undefined,
    }
}

fn math_member(name: &str) -> Value {
    match name {
        "PI" => Value::Number(std::f64::consts::PI),
        "min" => Value::Native(b(BuiltinId::MathMin)),
        "max" => Value::Native(b(BuiltinId::MathMax)),
        "floor" => Value::Native(b(BuiltinId::MathFloor)),
        "ceil" => Value::Native(b(BuiltinId::MathCeil)),
        "round" => Value::Native(b(BuiltinId::MathRound)),
        "trunc" => Value::Native(b(BuiltinId::MathTrunc)),
        "abs" => Value::Native(b(BuiltinId::MathAbs)),
        "sign" => Value::Native(b(BuiltinId::MathSign)),
        "sqrt" => Value::Native(b(BuiltinId::MathSqrt)),
        "pow" => Value::Native(b(BuiltinId::MathPow)),
        "log" => Value::Native(b(BuiltinId::MathLog)),
        "log2" => Value::Native(b(BuiltinId::MathLog2)),
        "log10" => Value::Native(b(BuiltinId::MathLog10)),
        "exp" => Value::Native(b(BuiltinId::MathExp)),
        "imul" => Value::Native(b(BuiltinId::MathImul)),
        "clz32" => Value::Native(b(BuiltinId::MathClz32)),
        _ => Value::Undefined,
    }
}

pub(crate) fn array_method_value(name: &str, this: Value) -> Value {
    let Some(h) = this.handle() else {
        return Value::Undefined;
    };
    let id = match name {
        "at" => BuiltinId::ArrAt,
        "push" => BuiltinId::ArrPush,
        "pop" => BuiltinId::ArrPop,
        "shift" => BuiltinId::ArrShift,
        "unshift" => BuiltinId::ArrUnshift,
        "slice" => BuiltinId::ArrSlice,
        "concat" => BuiltinId::ArrConcat,
        "join" => BuiltinId::ArrJoin,
        "includes" => BuiltinId::ArrIncludes,
        "indexOf" => BuiltinId::ArrIndexOf,
        "lastIndexOf" => BuiltinId::ArrLastIndexOf,
        "reverse" => BuiltinId::ArrReverse,
        "toReversed" => BuiltinId::ArrToReversed,
        "fill" => BuiltinId::ArrFill,
        "flat" => BuiltinId::ArrFlat,
        "entries" => BuiltinId::ArrEntries,
        "map" => BuiltinId::ArrMap,
        "filter" => BuiltinId::ArrFilter,
        "forEach" => BuiltinId::ArrForEach,
        "find" => BuiltinId::ArrFind,
        "findIndex" => BuiltinId::ArrFindIndex,
        "findLast" => BuiltinId::ArrFindLast,
        "findLastIndex" => BuiltinId::ArrFindLastIndex,
        "some" => BuiltinId::ArrSome,
        "every" => BuiltinId::ArrEvery,
        "reduce" => BuiltinId::ArrReduce,
        "flatMap" => BuiltinId::ArrFlatMap,
        "sort" => BuiltinId::ArrSort,
        _ => return Value::Undefined,
    };
    Value::Method(b(id), h)
}

pub(crate) fn string_method_value(name: &str, this: Value) -> Value {
    let Some(h) = this.handle() else {
        return Value::Undefined;
    };
    let id = match name {
        "at" => BuiltinId::StrAt,
        "charAt" => BuiltinId::StrCharAt,
        "slice" => BuiltinId::StrSlice,
        "substring" => BuiltinId::StrSubstring,
        "split" => BuiltinId::StrSplit,
        "trim" => BuiltinId::StrTrim,
        "trimStart" => BuiltinId::StrTrimStart,
        "trimEnd" => BuiltinId::StrTrimEnd,
        "startsWith" => BuiltinId::StrStartsWith,
        "endsWith" => BuiltinId::StrEndsWith,
        "includes" => BuiltinId::StrIncludes,
        "indexOf" => BuiltinId::StrIndexOf,
        "lastIndexOf" => BuiltinId::StrLastIndexOf,
        "toLowerCase" => BuiltinId::StrToLowerCase,
        "toUpperCase" => BuiltinId::StrToUpperCase,
        "replace" => BuiltinId::StrReplace,
        "replaceAll" => BuiltinId::StrReplaceAll,
        "padStart" => BuiltinId::StrPadStart,
        "padEnd" => BuiltinId::StrPadEnd,
        "repeat" => BuiltinId::StrRepeat,
        "concat" => BuiltinId::StrConcat,
        "localeCompare" => BuiltinId::StrLocaleCompare,
        "matches" => BuiltinId::StrMatches,
        "toBytes" => BuiltinId::StrToBytes,
        _ => return Value::Undefined,
    };
    Value::Method(b(id), h)
}

pub(crate) fn promise_method_value(name: &str, this: Value) -> Value {
    let Some(h) = this.handle() else {
        return Value::Undefined;
    };
    let id = match name {
        "then" => BuiltinId::PromiseThen,
        "catch" => BuiltinId::PromiseCatch,
        _ => return Value::Undefined,
    };
    Value::Method(b(id), h)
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
pub(crate) struct PreludeFns {
    pub(crate) map: Option<usize>,
    pub(crate) filter: Option<usize>,
    pub(crate) for_each: Option<usize>,
    pub(crate) find: Option<usize>,
    pub(crate) find_index: Option<usize>,
    pub(crate) find_last: Option<usize>,
    pub(crate) find_last_index: Option<usize>,
    pub(crate) some: Option<usize>,
    pub(crate) every: Option<usize>,
    pub(crate) reduce: Option<usize>,
    pub(crate) flat_map: Option<usize>,
    pub(crate) from_map: Option<usize>,
    pub(crate) sort: Option<usize>,
    pub(crate) then: Option<usize>,
    pub(crate) all_settled: Option<usize>,
}

pub(crate) struct Prelude {
    pub(crate) compiled: Compiled,
    pub(crate) fns: PreludeFns,
}

impl Prelude {
    pub(crate) fn for_builtin(&self, id: BuiltinId) -> Option<usize> {
        match id {
            BuiltinId::ArrMap => self.fns.map,
            BuiltinId::ArrFilter => self.fns.filter,
            BuiltinId::ArrForEach => self.fns.for_each,
            BuiltinId::ArrFind => self.fns.find,
            BuiltinId::ArrFindIndex => self.fns.find_index,
            BuiltinId::ArrFindLast => self.fns.find_last,
            BuiltinId::ArrFindLastIndex => self.fns.find_last_index,
            BuiltinId::ArrSome => self.fns.some,
            BuiltinId::ArrEvery => self.fns.every,
            BuiltinId::ArrReduce => self.fns.reduce,
            BuiltinId::ArrFlatMap => self.fns.flat_map,
            BuiltinId::ArrSort => self.fns.sort,
            BuiltinId::PromiseThen | BuiltinId::PromiseCatch => self.fns.then,
            BuiltinId::PromiseAllSettled => self.fns.all_settled,
            _ => None,
        }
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
        let mut fns = PreludeFns::default();
        for (name, at) in names.zip(closures) {
            match name {
                "map" => fns.map = Some(at),
                "filter" => fns.filter = Some(at),
                "forEach" => fns.for_each = Some(at),
                "find" => fns.find = Some(at),
                "findIndex" => fns.find_index = Some(at),
                "findLast" => fns.find_last = Some(at),
                "findLastIndex" => fns.find_last_index = Some(at),
                "some" => fns.some = Some(at),
                "every" => fns.every = Some(at),
                "reduce" => fns.reduce = Some(at),
                "flatMap" => fns.flat_map = Some(at),
                "fromMap" => fns.from_map = Some(at),
                "sort" => fns.sort = Some(at),
                "then" => fns.then = Some(at),
                "allSettled" => fns.all_settled = Some(at),
                _ => {}
            }
        }
        Some(Prelude { compiled, fns })
    };
    compile().unwrap_or(Prelude {
        compiled: Compiled::default(),
        fns: PreludeFns::default(),
    })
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
    let len_f = f64::from(u32::try_from(len).unwrap_or(u32::MAX));
    let x = int(x);
    let at = if x < 0.0 {
        (len_f + x).max(0.0)
    } else {
        x.min(len_f)
    };
    crate::vm::index(at).unwrap_or(len)
}

fn to_uint32(x: f64) -> u32 {
    if !x.is_finite() || x == 0.0 {
        return 0;
    }
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    if m == 0.0 {
        return 0;
    }
    let bits = m.to_bits();
    let Some(exp) = ((bits >> 52) & 0x7ff).checked_sub(1023) else {
        return 0;
    };
    let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
    let Some(shift) = 52_u64.checked_sub(exp) else {
        return 0;
    };
    u32::try_from(mantissa >> shift).unwrap_or(0)
}

fn math_name(id: BuiltinId) -> &'static str {
    match id {
        BuiltinId::MathMin => "Math.min",
        BuiltinId::MathMax => "Math.max",
        BuiltinId::MathFloor => "Math.floor",
        BuiltinId::MathCeil => "Math.ceil",
        BuiltinId::MathRound => "Math.round",
        BuiltinId::MathTrunc => "Math.trunc",
        BuiltinId::MathAbs => "Math.abs",
        BuiltinId::MathSign => "Math.sign",
        BuiltinId::MathSqrt => "Math.sqrt",
        BuiltinId::MathPow => "Math.pow",
        BuiltinId::MathLog => "Math.log",
        BuiltinId::MathLog2 => "Math.log2",
        BuiltinId::MathLog10 => "Math.log10",
        BuiltinId::MathExp => "Math.exp",
        BuiltinId::MathImul => "Math.imul",
        BuiltinId::MathClz32 => "Math.clz32",
        _ => "Math",
    }
}

fn global_name(id: BuiltinId) -> &'static str {
    match id {
        BuiltinId::Console => "console",
        BuiltinId::Json => "JSON",
        BuiltinId::Math => "Math",
        BuiltinId::Object => "Object",
        BuiltinId::Array => "Array",
        BuiltinId::Promise => "Promise",
        BuiltinId::Shed => "shed",
        _ => "value",
    }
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
        match id {
            BuiltinId::ConsoleLog => self.log(args),
            BuiltinId::JsonParse => self.json_parse(args),
            BuiltinId::JsonStringify => self.json_stringify(args),
            BuiltinId::MathMin
            | BuiltinId::MathMax
            | BuiltinId::MathFloor
            | BuiltinId::MathCeil
            | BuiltinId::MathRound
            | BuiltinId::MathTrunc
            | BuiltinId::MathAbs
            | BuiltinId::MathSign
            | BuiltinId::MathSqrt
            | BuiltinId::MathPow
            | BuiltinId::MathLog
            | BuiltinId::MathLog2
            | BuiltinId::MathLog10
            | BuiltinId::MathExp
            | BuiltinId::MathImul
            | BuiltinId::MathClz32 => self.math(id, args),
            BuiltinId::StrAt
            | BuiltinId::StrCharAt
            | BuiltinId::StrSlice
            | BuiltinId::StrSubstring
            | BuiltinId::StrSplit
            | BuiltinId::StrTrim
            | BuiltinId::StrTrimStart
            | BuiltinId::StrTrimEnd
            | BuiltinId::StrStartsWith
            | BuiltinId::StrEndsWith
            | BuiltinId::StrIncludes
            | BuiltinId::StrIndexOf
            | BuiltinId::StrLastIndexOf
            | BuiltinId::StrToLowerCase
            | BuiltinId::StrToUpperCase
            | BuiltinId::StrReplace
            | BuiltinId::StrReplaceAll
            | BuiltinId::StrPadStart
            | BuiltinId::StrPadEnd
            | BuiltinId::StrRepeat
            | BuiltinId::StrConcat
            | BuiltinId::StrLocaleCompare
            | BuiltinId::StrMatches
            | BuiltinId::StrToBytes => self.string_method(id, this, args),
            BuiltinId::ArrAt
            | BuiltinId::ArrPush
            | BuiltinId::ArrPop
            | BuiltinId::ArrShift
            | BuiltinId::ArrUnshift
            | BuiltinId::ArrSlice
            | BuiltinId::ArrConcat
            | BuiltinId::ArrJoin
            | BuiltinId::ArrIncludes
            | BuiltinId::ArrIndexOf
            | BuiltinId::ArrLastIndexOf
            | BuiltinId::ArrReverse
            | BuiltinId::ArrToReversed
            | BuiltinId::ArrFill
            | BuiltinId::ArrFlat
            | BuiltinId::ArrEntries => self.array_method(id, this, args),
            BuiltinId::ObjectKeys
            | BuiltinId::ObjectValues
            | BuiltinId::ObjectEntries
            | BuiltinId::ObjectFromEntries
            | BuiltinId::ObjectAssign
            | BuiltinId::ObjectHasOwn => self.object_call(id, args),
            BuiltinId::PromiseAll
            | BuiltinId::PromiseRace
            | BuiltinId::PromiseResolve
            | BuiltinId::PromiseReject => self.promise_static(id, args),
            _ => self.global_or_static(id, args),
        }
    }

    fn log(&mut self, args: &[Value]) -> Done<Value> {
        let mut line = String::new();
        for (i, v) in args.iter().enumerate() {
            if i > 0 {
                line.push(' ');
            }
            self.write_text(&mut line, *v)
                .map_err(|m| Flow::Error("TypeError", m))?;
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
                let text = self.text(v).map_err(|m| Flow::Error("TypeError", m))?;
                self.string(text)?
            }
            BuiltinId::Number => Value::Number(self.to_number(v)),
            BuiltinId::Boolean => Value::Bool(self.truthy(v)),
            BuiltinId::IsNaN => Value::Bool(self.to_number(v).is_nan()),
            BuiltinId::Error => {
                let message = match v {
                    Value::Undefined => String::new(),
                    v => self.text(v).map_err(|m| Flow::Error("TypeError", m))?,
                };
                self.error("Error", &message)?
            }
            BuiltinId::ParseInt => {
                let text = self.text(v).map_err(|m| Flow::Error("TypeError", m))?;
                let radix = int(self.number(args, 1, 0.0, "parseInt's radix")?);
                Value::Number(parse_int(&text, radix.rem_euclid(4_294_967_296.0)))
            }
            BuiltinId::ParseFloat => {
                let text = self.text(v).map_err(|m| Flow::Error("TypeError", m))?;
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
            _ => return type_error(format!("{} is not a function", global_name(id))),
        })
    }

    pub(crate) fn array_from_call(&mut self, at: usize, args: &[Value]) -> Done {
        let v = arg(args, 0);
        let map_fn = arg(args, 1);
        if map_fn != Value::Undefined && self.kind(map_fn) != "function" {
            return type_error(format!("{} is not a function", self.kind(map_fn)));
        }
        let items = match self.cell(v) {
            Some(Cell::Array(items)) => {
                let items = items.clone();
                self.touch(items.len())?;
                items
            }
            Some(Cell::Str(_)) => {
                let items = self.items(v)?;
                self.touch(items.len())?;
                items
            }
            Some(Cell::Object(_)) => {
                let len_val = self.get(v, "length")?;
                let raw_len = if len_val == Value::Undefined {
                    0.0
                } else {
                    self.to_number(len_val)
                };
                let len = if raw_len.is_nan() || raw_len <= 0.0 {
                    0
                } else {
                    place(raw_len, usize::MAX >> 1)
                };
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
        if map_fn == Value::Undefined {
            self.replace(self.stack.len().saturating_sub(at), arr);
            return Ok(());
        }
        if let Some(function) = prelude().fns.from_map {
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
                    _ if s.trim_start_matches(['+', '-']) == "Infinity" => {
                        if s.starts_with('-') {
                            f64::NEG_INFINITY
                        } else {
                            f64::INFINITY
                        }
                    }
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
        let what = math_name(id);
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
        return if s.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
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
