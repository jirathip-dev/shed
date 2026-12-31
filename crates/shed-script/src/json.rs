use std::fmt;
use std::sync::Arc;

use serde_json::Value as Json;

use crate::Host;
use crate::builtins::arg;
use crate::value::{Cell, Value};
use crate::vm::{Done, Flow, Limit, Run, number_text, safe_i64, type_error, write_number};

const DEPTH: usize = 200;

struct Path<'a> {
    up: Option<&'a Path<'a>>,
    step: Step<'a>,
    depth: usize,
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Field(&'a str),
    Item(usize),
}

impl<'a> Path<'a> {
    fn root(name: &'a str) -> Self {
        Path {
            up: None,
            step: Step::Field(name),
            depth: 0,
        }
    }

    fn child(&'a self, step: Step<'a>) -> Self {
        Path {
            up: Some(self),
            step,
            depth: self.depth + 1,
        }
    }
}

impl fmt::Display for Path<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(up) = self.up {
            write!(f, "{up}")?;
        }
        match self.step {
            Step::Field(name) if self.up.is_none() => f.write_str(name),
            Step::Field(key) => write!(f, ".{key}"),
            Step::Item(at) => write!(f, "[{at}]"),
        }
    }
}

enum Shape<'a> {
    Skip,
    Null,
    Bool(bool),
    Number(f64),
    Str(&'a str),
    Array(&'a [Value]),
    Object(&'a [(Arc<str>, Value)]),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Style<'a> {
    pub(crate) indent: &'a str,
    pub(crate) lenient: bool,
}

impl<H: Host> Run<'_, H> {
    fn shape(&self, value: Value, path: &Path<'_>, lenient: bool) -> Result<Shape<'_>, String> {
        if path.depth > DEPTH {
            return Err(format!(
                "{path} is nested over {DEPTH} deep (does it hold itself?)"
            ));
        }
        Ok(match value {
            Value::Undefined => Shape::Skip,
            Value::Null => Shape::Null,
            Value::Bool(b) => Shape::Bool(b),
            Value::Number(x) if x.is_finite() => Shape::Number(x),
            Value::Number(_) if lenient => Shape::Null,
            Value::Number(x) => {
                return Err(format!(
                    "{path} is {}: JSON has no such number",
                    number_text(x)
                ));
            }
            _ => match self.cell(value) {
                Some(Cell::Str(s)) => Shape::Str(s),
                Some(Cell::Array(items)) => Shape::Array(items),
                Some(Cell::Object(fields)) => Shape::Object(fields),
                _ if lenient => Shape::Skip,
                Some(Cell::Promise { .. }) => {
                    return Err(format!(
                        "{path} is a Promise: await it (Promise.all for a list)"
                    ));
                }
                _ => return Err(format!("{path} is {}: JSON cannot carry it", self.a(value))),
            },
        })
    }

    pub(crate) fn json(&self, value: Value, name: &str, left: &mut usize) -> Done<Json> {
        let json = self.to_json(value, &Path::root(name), left)?;
        Ok(json.unwrap_or(Json::Null))
    }

    fn to_json(&self, value: Value, path: &Path<'_>, left: &mut usize) -> Done<Option<Json>> {
        let shape = self.shape(value, path, false).or_else(type_error)?;
        let bytes = self.cell(value).map_or(0, Cell::bytes);
        *left = left.checked_sub(bytes).ok_or(Flow::Limit(Limit::Memory))?;
        Ok(Some(match shape {
            Shape::Skip => return Ok(None),
            Shape::Null => Json::Null,
            Shape::Bool(b) => Json::Bool(b),
            Shape::Number(x) => safe_i64(x).map_or_else(|| Json::from(x), Json::from),
            Shape::Str(s) => Json::from(s),
            Shape::Array(items) => {
                let items = items.iter().enumerate().map(|(at, v)| {
                    let item = self.to_json(*v, &path.child(Step::Item(at)), left)?;
                    Ok(item.unwrap_or(Json::Null))
                });
                Json::Array(items.collect::<Done<_>>()?)
            }
            Shape::Object(fields) => {
                let mut map = serde_json::Map::with_capacity(fields.len());
                for (key, v) in fields {
                    if let Some(v) = self.to_json(*v, &path.child(Step::Field(key)), left)? {
                        map.insert(key.to_string(), v);
                    }
                }
                Json::Object(map)
            }
        }))
    }

    pub(crate) fn json_text(&self, value: Value) -> Done<String> {
        let style = Style::default();
        let mut text = String::with_capacity(self.json_size(value, style)?);
        self.put_json(&mut text, value, style)?;
        Ok(text)
    }

    pub(crate) fn json_size(&self, value: Value, style: Style<'_>) -> Done<usize> {
        let mut size = Size {
            bytes: 0,
            limit: self.limits.memory,
        };
        self.put_json(&mut size, value, style)?;
        Ok(size.bytes)
    }

    pub(crate) fn put_json(
        &self,
        out: &mut impl fmt::Write,
        value: Value,
        style: Style<'_>,
    ) -> Done {
        let path = Path::root("the value");
        let shape = self
            .shape(value, &path, style.lenient)
            .or_else(type_error)?;
        self.put(out, &shape, &path, style)
    }

    fn put(
        &self,
        out: &mut impl fmt::Write,
        shape: &Shape<'_>,
        path: &Path<'_>,
        style: Style<'_>,
    ) -> Done {
        match *shape {
            Shape::Skip | Shape::Null => out.write_str("null")?,
            Shape::Bool(b) => out.write_str(if b { "true" } else { "false" })?,
            Shape::Number(x) => write_number(out, x)?,
            Shape::Str(s) => write_json_str(out, s)?,
            Shape::Array(items) => {
                let items = items.iter().enumerate();
                let items = items.map(|(at, v)| (Step::Item(at), *v));
                self.put_list(out, ('[', ']'), items, path, style)?;
            }
            Shape::Object(fields) => {
                let fields = fields.iter().map(|(key, v)| (Step::Field(key), *v));
                self.put_list(out, ('{', '}'), fields, path, style)?;
            }
        }
        Ok(())
    }

    fn put_list<'v>(
        &self,
        out: &mut impl fmt::Write,
        (open, close): (char, char),
        items: impl Iterator<Item = (Step<'v>, Value)>,
        path: &Path<'_>,
        style: Style<'_>,
    ) -> Done {
        let mut empty = true;
        out.write_char(open)?;
        for (step, v) in items {
            let path = path.child(step);
            let shape = self.shape(v, &path, style.lenient).or_else(type_error)?;
            if matches!((step, &shape), (Step::Field(_), Shape::Skip)) {
                continue;
            }
            if !empty {
                out.write_char(',')?;
            }
            empty = false;
            write_line(out, style.indent, path.depth)?;
            if let Step::Field(key) = step {
                write_json_str(out, key)?;
                out.write_str(if style.indent.is_empty() { ":" } else { ": " })?;
            }
            self.put(out, &shape, &path, style)?;
        }
        if !empty {
            write_line(out, style.indent, path.depth)?;
        }
        out.write_char(close)?;
        Ok(())
    }

    pub(crate) fn json_value(&mut self, json: &Json) -> Done<Value> {
        Ok(match json {
            Json::Null => Value::Null,
            Json::Bool(b) => Value::Bool(*b),
            Json::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
            Json::String(s) => self.string(s.as_str())?,
            Json::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for v in items {
                    out.push(self.json_value(v)?);
                }
                self.alloc(Cell::Array(out))?
            }
            Json::Object(map) => {
                let mut fields = Vec::with_capacity(map.len());
                for (key, v) in map {
                    fields.push((Arc::from(key.as_str()), self.json_value(v)?));
                }
                self.alloc(Cell::Object(fields))?
            }
        })
    }

    pub(crate) fn json_parse(&mut self, args: &[Value]) -> Done<Value> {
        let Some(len) = self.str(arg(args, 0)).map(str::len) else {
            return Err(Flow::Error("TypeError", "JSON.parse takes a string".into()));
        };
        self.room(len)?;
        self.touch(len / 64)?;
        let text = self.str(arg(args, 0)).unwrap_or("");
        let json = serde_json::from_str(text)
            .map_err(|e| Flow::Error("SyntaxError", format!("JSON.parse: {e}")))?;
        self.json_value(&json)
    }

    pub(crate) fn json_stringify(&mut self, args: &[Value]) -> Done<Value> {
        if !matches!(arg(args, 1), Value::Undefined | Value::Null) {
            return Err(Flow::Error(
                "TypeError",
                "JSON.stringify takes no replacer: pass null, and map the value first".into(),
            ));
        }
        let indent = match (arg(args, 2), self.str(arg(args, 2))) {
            (Value::Number(n), _) => {
                " ".repeat(crate::vm::index(n.clamp(0.0, 10.0).trunc()).unwrap_or(0))
            }
            (_, Some(s)) => s.chars().take(10).collect(),
            _ => String::new(),
        };
        let value = arg(args, 0);
        let style = Style {
            indent: &indent,
            lenient: true,
        };
        let shape = self.shape(value, &Path::root("the value"), true);
        if matches!(shape, Ok(Shape::Skip)) {
            return Ok(Value::Undefined);
        }
        let size = self.json_size(value, style)?;
        self.room(size)?;
        self.touch(size / 64)?;
        let mut text = String::with_capacity(size);
        self.put_json(&mut text, value, style)?;
        self.string(text)
    }
}

struct Size {
    bytes: usize,
    limit: usize,
}

impl fmt::Write for Size {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes = self.bytes.saturating_add(s.len());
        if self.bytes > self.limit {
            return Err(fmt::Error);
        }
        Ok(())
    }
}

impl From<fmt::Error> for Flow {
    fn from(_: fmt::Error) -> Self {
        Flow::Limit(Limit::Memory)
    }
}

fn write_line(out: &mut impl fmt::Write, indent: &str, depth: usize) -> fmt::Result {
    if !indent.is_empty() {
        out.write_char('\n')?;
        for _ in 0..depth {
            out.write_str(indent)?;
        }
    }
    Ok(())
}

fn write_json_str(out: &mut impl fmt::Write, s: &str) -> fmt::Result {
    out.write_char('"')?;
    let mut start = 0;
    for (at, b) in s.bytes().enumerate() {
        let escape = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            0x08 => "\\b",
            0x0c => "\\f",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x00..=0x1f => "",
            _ => continue,
        };
        out.write_str(s.get(start..at).unwrap_or_default())?;
        if escape.is_empty() {
            out.write_str(if b < 0x10 { "\\u000" } else { "\\u001" })?;
            out.write_char(char::from_digit(u32::from(b & 0x0f), 16).unwrap_or('0'))?;
        } else {
            out.write_str(escape)?;
        }
        start = at + 1;
    }
    out.write_str(s.get(start..).unwrap_or_default())?;
    out.write_char('"')
}
