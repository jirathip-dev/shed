use std::fmt;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use serde_json::{Value as Json, json};

use crate::builtins::string::pad;
use crate::json::Style;
use crate::value::{Cell, Value};
use crate::vm::{Counts, Limits, Run, Step};
use crate::{Call, Host, HostError, Program, ScriptError};

struct Echo;

impl Host for Echo {
    fn call(&self, method: &str, params: Json) -> Call<'_> {
        let answer = if method == "get" {
            Err(HostError {
                name: "ShedError".into(),
                code: "NO_SUCH_TERMINAL".into(),
                message: "no such terminal".into(),
            })
        } else {
            Ok(params)
        };
        Box::pin(std::future::ready(answer))
    }
}

type Outcome = (Result<Json, ScriptError>, Counts, Vec<String>);

fn drive(program: &Program, limits: Limits) -> Result<Outcome, TestCaseError> {
    let mut run = Run::new(program, limits, &Echo);
    let mut before = 0;
    let mut idle = 0;
    let outcome = loop {
        let step = run.step();
        let steps = run.counts().steps;
        prop_assert!(steps <= limits.fuel, "{} steps", steps);
        prop_assert!(
            run.heap.bytes() <= limits.memory,
            "{} bytes",
            run.heap.bytes()
        );
        prop_assert!(run.frames.len() <= limits.depth.max(1));
        if let Step::Done(outcome) = step {
            break outcome;
        }
        idle = if steps == before { idle + 1 } else { 0 };
        prop_assert!(idle < 100, "a run that neither ends nor steps");
        before = steps;
        let settled = pin!(run.settle()).poll(&mut Context::from_waker(Waker::noop()));
        prop_assert_eq!(settled, Poll::Ready(()));
    };
    let counts = run.counts();
    prop_assert!(counts.calls <= limits.calls);
    let logged: usize = run.logs().iter().map(String::len).sum();
    prop_assert!(logged <= limits.logs, "{} log bytes", logged);
    Ok((outcome, counts, run.logs().to_vec()))
}

fn expr() -> impl Strategy<Value = String> {
    let leaf = [
        "0",
        "1",
        "2.5",
        "1e9",
        "'ab'",
        "'é世'",
        "``",
        "true",
        "null",
        "undefined",
        "a",
        "b",
        "c",
        "f",
        "[]",
        "{}",
        "NaN",
        "a.length",
        "[1, 2, 3]",
        "({ k: 1, j: [2] })",
    ];
    let leaf = leaf.map(|e| if e == "{}" { "({})" } else { e });
    select(leaf.to_vec())
        .prop_map(str::to_owned)
        .prop_recursive(4, 24, 3, |e| {
            let op = select(
                &[
                    "+", "-", "*", "/", "%", "**", "===", "!==", "<", ">=", "&&", "||", "??",
                ][..],
            );
            let unary = select(&["!", "-", "typeof "][..]);
            let method = select(
                &[
                    "length",
                    "k",
                    "at(1)",
                    "push(a)",
                    "pop()",
                    "slice(1)",
                    "concat(b)",
                    "join('-')",
                    "map(x => x + 1)",
                    "filter(x => x)",
                    "sort()",
                    "reverse()",
                    "flat()",
                    "split('')",
                    "repeat(9)",
                    "padStart(40, 'x')",
                    "toUpperCase()",
                    "indexOf('b')",
                    "fill(a)",
                    "reduce((x, y) => x + y, '')",
                    "replaceAll('a', 'bb')",
                    "includes(1)",
                ][..],
            );
            let global = select(
                &[
                    "JSON.stringify",
                    "Object.keys",
                    "Object.entries",
                    "Array.isArray",
                    "String",
                    "Number",
                    "Math.floor",
                    "parseInt",
                    "f",
                    "await shed.ls",
                    "await shed.get",
                ][..],
            );
            prop_oneof![
                (e.clone(), op, e.clone()).prop_map(|(x, op, y)| format!("(({x}) {op} ({y}))")),
                (unary, e.clone()).prop_map(|(op, x)| format!("({op}({x}))")),
                (e.clone(), method).prop_map(|(x, m)| format!("({x}).{m}")),
                (global, e.clone()).prop_map(|(g, x)| format!("({g}({x}))")),
                (e.clone(), e.clone(), e.clone())
                    .prop_map(|(x, y, z)| format!("(({x}) ? {y} : {z})")),
                (e.clone(), e.clone()).prop_map(|(x, y)| format!("[{x}, ...[{y}], `${{{x}}}!`]")),
                (e.clone(), e.clone()).prop_map(|(x, y)| format!("({{ k: {x}, [{y}]: 1 }})")),
                (e.clone(), e).prop_map(|(x, y)| format!("({x})[{y}]")),
            ]
        })
}

fn body() -> impl Strategy<Value = String> {
    let plain = prop_oneof![
        3 => (select(&["a", "b", "c"][..]), select(&["=", "+="][..]), expr())
            .prop_map(|(name, op, e)| format!("{name} {op} {e}")),
        1 => expr().prop_map(|e| format!("console.log({e})")),
        1 => expr().prop_map(|e| format!("throw {e}")),
        1 => expr().prop_map(|e| format!("return {e}")),
    ];
    plain.prop_recursive(3, 20, 4, |s| {
        let many = vec(s, 1..4).prop_map(|all| all.join("\n"));
        prop_oneof![
            (expr(), many.clone()).prop_map(|(e, b)| format!("if ({e}) {{\n{b}\n}}")),
            (expr(), many.clone()).prop_map(|(e, b)| format!("while ({e}) {{\n{b}\n}}")),
            (0_u8..20, many.clone())
                .prop_map(|(n, b)| format!("for (let i = 0; i < {n}; i++) {{\n{b}\n}}")),
            (expr(), many.clone())
                .prop_map(|(e, b)| format!("for (const x of [{e}, 1]) {{\n{b}\n}}")),
            (many.clone(), many)
                .prop_map(|(b, c)| format!("try {{\n{b}\n}} catch (e) {{\n{c}\n}}")),
        ]
    })
}

fn program() -> impl Strategy<Value = String> {
    (expr(), vec(body(), 1..6)).prop_map(|(inner, all)| {
        let inner = inner.replace("await shed.", "shed.");
        let head = "let a = 1\nlet b = 'b'\nlet c = [1]\n";
        format!(
            "{head}const f = (n) => {{\nif (n === 'stop') return 1\nreturn {inner}\n}}\n{}",
            all.join("\n")
        )
    })
}

fn limits() -> impl Strategy<Value = Limits> {
    (
        0_u64..30_000,
        0_usize..200_000,
        1_usize..40,
        0_u64..4,
        0_usize..200,
    )
        .prop_map(|(fuel, memory, depth, calls, logs)| Limits {
            fuel,
            memory,
            depth,
            calls,
            logs,
        })
}

proptest! {
    #[test]
    fn prop_a_run_ends_inside_its_limits_and_twice_the_same(code in program(), limits in limits()) {
        let program = Program::parse(&code);
        prop_assert!(program.is_ok(), "{:?}", program.err());
        if let Ok(program) = program {
            prop_assert_eq!(drive(&program, limits)?, drive(&program, limits)?);
        }
    }

    #[test]
    fn prop_any_text_parses_or_is_a_syntax_error(code in any::<String>()) {
        if let Err(error) = Program::parse(&code) {
            prop_assert_eq!(error.name, "SyntaxError");
        }
    }

    #[test]
    fn prop_broken_programs_run_or_are_refused(
        code in program(),
        (at, len) in (any::<prop::sample::Index>(), 0_usize..12),
    ) {
        let mut chars: Vec<char> = code.chars().collect();
        let at = at.index(chars.len());
        chars.drain(at..(at + len).min(chars.len()));
        match Program::parse(&String::from_iter(chars)) {
            Ok(program) => {
                let limits = Limits { fuel: 5_000, memory: 100_000, ..Limits::default() };
                drive(&program, limits).map(|_| ())?;
            }
            Err(error) => prop_assert_eq!(error.name, "SyntaxError"),
        }
    }
}

fn items<'a>(run: &'a Run<'_, Echo>, array: Value) -> &'a [Value] {
    match run.cell(array) {
        Some(Cell::Array(items)) => items,
        _ => &[],
    }
}

#[derive(Default)]
struct Longest(usize);

impl fmt::Write for Longest {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0 = self.0.max(s.len());
        Ok(())
    }
}

#[test]
fn json_escapes_are_streamed() {
    let program = Program::parse("return 1").unwrap();
    let mut run = Run::new(&program, Limits::default(), &Echo);
    let text = run.string("\0\n\"".repeat(1000)).ok().unwrap();
    let mut longest = Longest::default();
    assert!(run.put_json(&mut longest, text, Style::default()).is_ok());
    assert!(longest.0 <= 6, "{} bytes written at once", longest.0);
}

#[test]
fn a_short_pad_of_a_long_text_allocates_its_size() {
    let long = "\u{1f600}".repeat(125_000);
    for start in [false, true] {
        let out = pad(&long, " ", 1, start);
        assert_eq!((out.len(), out.capacity()), (500_001, 500_001));
    }
}

proptest! {
    #[test]
    fn a_pad_allocates_its_size(
        text in "[a\u{e9}\u{4e16}\u{1f600}]{0,40}",
        fill in "[b\u{e9}\u{4e16}\u{1f600}]{1,4}",
        count in 1..60_usize,
        start: bool,
    ) {
        let out = pad(&text, &fill, count, start);
        prop_assert_eq!(out.capacity(), out.len());
        let fill: String = fill.chars().cycle().take(count).collect();
        prop_assert_eq!(out, if start { fill + &text } else { text + &fill });
    }

    #[test]
    fn json_text_has_the_size_reserved_for_it(
        texts in vec("[\\x00-\\x7f\u{e9}\u{1f600}]{0,20}", 0..8),
        indent in select(vec!["", "  "]),
    ) {
        let keyed = texts.iter().cloned().zip(texts.iter().map(|t| json!([t, 1.5, null])));
        let json = json!([texts, Json::Object(keyed.collect()), [], {}, true, -7]);
        let program = Program::parse("return 1").unwrap();
        let mut run = Run::new(&program, Limits::default(), &Echo);
        let Ok(value) = run.json_value(&json) else {
            return Err(TestCaseError::fail("no room for the value"));
        };
        let style = Style { indent, lenient: false };
        let mut text = String::new();
        prop_assert!(run.put_json(&mut text, value, style).is_ok());
        prop_assert_eq!(run.json_size(value, style).ok(), Some(text.len()));
        let want = if indent.is_empty() {
            serde_json::to_string(&json)
        } else {
            serde_json::to_string_pretty(&json)
        };
        prop_assert_eq!(text, want.unwrap());
    }

    #[test]
    fn a_native_sort_is_stable_and_in_place(
        numbers in vec(select(vec![-2.0, -0.0, 0.0, 1.0, 3.5, f64::INFINITY]), 2..80),
    ) {
        let program = Program::parse("return 1").unwrap();
        let mut run = Run::new(&program, Limits::default(), &Echo);
        let cells = numbers.iter().copied().map(Value::Number).collect();
        let Ok(array) = run.alloc(Cell::Array(cells)) else {
            return Err(TestCaseError::fail("no room for the array"));
        };
        let before = items(&run, array).as_ptr();
        prop_assert!(run.try_native_sort(array).is_ok());
        let bits = |x: &f64| x.to_bits();
        let after = items(&run, array);
        prop_assert_eq!(after.as_ptr(), before);
        let sorted: Vec<u64> = after.iter().map(|v| match v {
            Value::Number(x) => bits(x),
            _ => 0,
        }).collect();
        let mut want = numbers;
        want.sort_by(|a, b| a.partial_cmp(b).unwrap());
        prop_assert_eq!(sorted, want.iter().map(bits).collect::<Vec<_>>());
    }
}
