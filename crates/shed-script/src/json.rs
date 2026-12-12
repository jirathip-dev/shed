use std::sync::Arc;

use serde_json::Value as Json;

use crate::Host;
use crate::builtins::arg;
use crate::value::{Cell, Value};
use crate::vm::{Done, Flow, Run, number_text, safe_i64, write_number};

const DEPTH: usize = 200;

impl<H: Host> Run<'_, H> {
    pub(crate) fn json(&self, value: Value, path: &str, depth: usize) -> Result<Json, String> {
        Ok(self
            .to_json(value, path, depth, false)?
            .unwrap_or(Json::Null))
    }

    pub(crate) fn to_json(
        &self,
        value: Value,
        path: &str,
        depth: usize,
        lenient: bool,
    ) -> Result<Option<Json>, String> {
        if depth > DEPTH {
            return Err(format!(
                "{path} is nested over {DEPTH} deep (does it hold itself?)"
            ));
        }
        Ok(Some(match value {
            Value::Undefined => return Ok(None),
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(b),
            Value::Number(x) if x.is_finite() => {
                if let Some(n) = safe_i64(x) {
                    Json::from(n)
                } else {
                    serde_json::Number::from_f64(x).map_or(Json::Null, Json::Number)
                }
            }
            Value::Number(_) if lenient => Json::Null,
            Value::Number(x) => {
                return Err(format!(
                    "{path} is {}: JSON has no such number",
                    number_text(x)
                ));
            }
            _ => match self.cell(value) {
                Some(Cell::Str(s)) => Json::String(s.to_string()),
                Some(Cell::Array(items)) => Json::Array(
                    items
                        .iter()
                        .enumerate()
                        .map(|(at, v)| {
                            let path = format!("{path}[{at}]");
                            Ok(self
                                .to_json(*v, &path, depth + 1, lenient)?
                                .unwrap_or(Json::Null))
                        })
                        .collect::<Result<_, String>>()?,
                ),
                Some(Cell::Object(fields)) => {
                    let mut map = serde_json::Map::with_capacity(fields.len());
                    for (key, v) in fields {
                        let path = format!("{path}.{key}");
                        if let Some(v) = self.to_json(*v, &path, depth + 1, lenient)? {
                            map.insert(key.to_string(), v);
                        }
                    }
                    Json::Object(map)
                }
                _ if lenient => return Ok(None),
                Some(Cell::Promise { .. }) => {
                    return Err(format!(
                        "{path} is a Promise: await it (Promise.all for a list)"
                    ));
                }
                _ => return Err(format!("{path} is {}: JSON cannot carry it", self.a(value))),
            },
        }))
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
        let json = self
            .to_json(arg(args, 0), "the value", 0, true)
            .map_err(|m| Flow::Error("TypeError", m))?;
        match json {
            Some(json) => {
                let text = write(&json, &indent);
                self.touch(text.len() / 64)?;
                self.string(text)
            }
            None => Ok(Value::Undefined),
        }
    }
}

pub(crate) fn write(json: &Json, indent: &str) -> String {
    let mut out = String::new();
    put(&mut out, json, indent, 0);
    out
}

fn write_line(out: &mut String, indent: &str, depth: usize) {
    if !indent.is_empty() {
        out.push('\n');
        for _ in 0..depth {
            out.push_str(indent);
        }
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    let mut start = 0;
    for (at, b) in s.bytes().enumerate() {
        let esc = match b {
            b'"' => Some("\\\""),
            b'\\' => Some("\\\\"),
            0x08 => Some("\\b"),
            0x0c => Some("\\f"),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            b'\t' => Some("\\t"),
            0x00..=0x1f => None,
            _ => continue,
        };
        if let Some(chunk) = s.get(start..at) {
            out.push_str(chunk);
        }
        if let Some(seq) = esc {
            out.push_str(seq);
        } else {
            const HEX: [u8; 16] = *b"0123456789abcdef";
            out.push_str("\\u00");
            let hi = HEX.get(usize::from(b >> 4)).copied().unwrap_or(b'0');
            let lo = HEX.get(usize::from(b & 0x0f)).copied().unwrap_or(b'0');
            out.push(char::from(hi));
            out.push(char::from(lo));
        }
        start = at + 1;
    }
    if let Some(rest) = s.get(start..) {
        out.push_str(rest);
    }
    out.push('"');
}

fn put(out: &mut String, json: &Json, indent: &str, depth: usize) {
    match json {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(n) => write_number(out, n.as_f64().unwrap_or(0.0)),
        Json::String(s) => write_json_str(out, s),
        Json::Array(items) => {
            out.push('[');
            for (at, v) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                write_line(out, indent, depth + 1);
                put(out, v, indent, depth + 1);
            }
            if !items.is_empty() {
                write_line(out, indent, depth);
            }
            out.push(']');
        }
        Json::Object(map) => {
            out.push('{');
            for (at, (key, v)) in map.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                write_line(out, indent, depth + 1);
                write_json_str(out, key);
                out.push(':');
                if !indent.is_empty() {
                    out.push(' ');
                }
                put(out, v, indent, depth + 1);
            }
            if !map.is_empty() {
                write_line(out, indent, depth);
            }
            out.push('}');
        }
    }
}
