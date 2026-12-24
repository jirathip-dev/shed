use std::cmp::Ordering;

use shed_pattern::Pattern;

use super::{BuiltinId, arg, nth, place};
use crate::Host;
use crate::value::{Cell, Value};
use crate::vm::{Done, Flow, Run, count, type_error};

pub(crate) fn space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

fn byte_at(s: &str, len: usize, chars: usize) -> usize {
    if len == s.len() {
        chars.min(s.len())
    } else {
        s.char_indices().nth(chars).map_or(s.len(), |(at, _)| at)
    }
}

fn chars_in(s: &str, len: usize, bytes: usize) -> usize {
    if len == s.len() {
        bytes.min(s.len())
    } else {
        s.get(..bytes).map_or(0, |p| p.chars().count())
    }
}

fn method_name(id: BuiltinId) -> &'static str {
    match id {
        BuiltinId::StrAt => ".at",
        BuiltinId::StrCharAt => ".charAt",
        BuiltinId::StrSlice => ".slice",
        BuiltinId::StrSubstring => ".substring",
        BuiltinId::StrSplit => ".split",
        BuiltinId::StrStartsWith => ".startsWith",
        BuiltinId::StrEndsWith => ".endsWith",
        BuiltinId::StrIncludes => ".includes",
        BuiltinId::StrIndexOf => ".indexOf",
        BuiltinId::StrLastIndexOf => ".lastIndexOf",
        BuiltinId::StrReplace => ".replace",
        BuiltinId::StrReplaceAll => ".replaceAll",
        BuiltinId::StrPadStart => ".padStart",
        BuiltinId::StrPadEnd => ".padEnd",
        BuiltinId::StrRepeat => ".repeat",
        BuiltinId::StrLocaleCompare => ".localeCompare",
        BuiltinId::StrMatches => ".matches",
        _ => ".string",
    }
}

fn char_at(s: &str, len: usize, at: usize) -> Option<&str> {
    if len == s.len() {
        s.get(at..at + 1)
    } else {
        let (start, c) = s.char_indices().nth(at)?;
        s.get(start..start + c.len_utf8())
    }
}

impl<H: Host> Run<'_, H> {
    pub(crate) fn string_method(
        &mut self,
        id: BuiltinId,
        this: Value,
        args: &[Value],
    ) -> Done<Value> {
        let byte_len = self.str_info(this).map_or(0, |(s, _)| s.len());
        self.touch(byte_len / 64)?;
        let what = method_name(id);
        match id {
            BuiltinId::StrAt | BuiltinId::StrCharAt => self.str_char(id, this, args, what),
            BuiltinId::StrSlice | BuiltinId::StrSubstring => self.str_slice(id, this, args, what),
            BuiltinId::StrSplit => self.split(this, args),
            BuiltinId::StrTrim | BuiltinId::StrTrimStart | BuiltinId::StrTrimEnd => {
                let (s, len) = self.str_info(this).unwrap_or(("", 0));
                let ascii = len == s.len();
                let out: Box<str> = match id {
                    BuiltinId::StrTrim => s.trim_matches(space).into(),
                    BuiltinId::StrTrimStart => s.trim_start_matches(space).into(),
                    _ => s.trim_end_matches(space).into(),
                };
                if ascii {
                    self.ascii_string(out)
                } else {
                    self.string(out)
                }
            }
            BuiltinId::StrStartsWith
            | BuiltinId::StrEndsWith
            | BuiltinId::StrIncludes
            | BuiltinId::StrIndexOf
            | BuiltinId::StrLastIndexOf => self.search(id, this, args, what),
            BuiltinId::StrToLowerCase | BuiltinId::StrToUpperCase => {
                let (s, _) = self.str_info(this).unwrap_or(("", 0));
                let out = if id == BuiltinId::StrToLowerCase {
                    s.to_lowercase()
                } else {
                    s.to_uppercase()
                };
                self.string(out)
            }
            BuiltinId::StrReplace
            | BuiltinId::StrReplaceAll
            | BuiltinId::StrPadStart
            | BuiltinId::StrPadEnd
            | BuiltinId::StrRepeat => self.grow(id, this, args, what),
            BuiltinId::StrConcat => self.str_concat(this, args),
            BuiltinId::StrLocaleCompare => {
                let (s, _) = self.str_info(this).unwrap_or(("", 0));
                let t = self.str_arg(args, 0, what)?;
                Ok(Value::Number(match s.cmp(t) {
                    Ordering::Less => -1.0,
                    Ordering::Equal => 0.0,
                    Ordering::Greater => 1.0,
                }))
            }
            BuiltinId::StrMatches => self.str_matches(this, args, what),
            _ => {
                self.room(byte_len.saturating_mul(16))?;
                let (s, _) = self.str_info(this).unwrap_or(("", 0));
                let bytes = s.bytes().map(|b| Value::Number(b.into())).collect();
                self.alloc(Cell::Array(bytes))
            }
        }
    }

    fn str_char(&mut self, id: BuiltinId, this: Value, args: &[Value], what: &str) -> Done<Value> {
        let x = self.number(args, 0, 0.0, what)?;
        let (s, len) = self.str_info(this).unwrap_or(("", 0));
        let ascii = len == s.len();
        let at = if id == BuiltinId::StrAt {
            nth(x, len)
        } else {
            crate::vm::index(x.trunc())
        };
        let slice: Box<str> = match at.and_then(|at| char_at(s, len, at)) {
            Some(c) => c.into(),
            None if id == BuiltinId::StrAt => return Ok(Value::Undefined),
            None => "".into(),
        };
        if ascii {
            self.ascii_string(slice)
        } else {
            self.string(slice)
        }
    }

    fn str_slice(&mut self, id: BuiltinId, this: Value, args: &[Value], what: &str) -> Done<Value> {
        let mut from = self.number(args, 0, 0.0, what)?;
        let mut to = self.number(args, 1, f64::INFINITY, what)?;
        if id == BuiltinId::StrSubstring {
            (from, to) = (
                from.max(0.0).min(to.max(0.0)),
                from.max(0.0).max(to.max(0.0)),
            );
        }
        let (s, len) = self.str_info(this).unwrap_or(("", 0));
        let ascii = len == s.len();
        let (from, to) = (place(from, len), place(to, len));
        let slice: Box<str> = if from >= to {
            "".into()
        } else {
            let start = byte_at(s, len, from);
            let end = byte_at(s, len, to);
            s.get(start..end).unwrap_or("").into()
        };
        if ascii {
            self.ascii_string(slice)
        } else {
            self.string(slice)
        }
    }

    fn str_concat(&mut self, this: Value, args: &[Value]) -> Done<Value> {
        let mut out = String::from(self.str_info(this).map_or("", |(s, _)| s));
        for v in args {
            self.write_text(&mut out, *v)
                .map_err(|m| Flow::Error("TypeError", m))?;
        }
        self.room(out.len())?;
        self.string(out)
    }

    fn str_matches(&mut self, this: Value, args: &[Value], what: &str) -> Done<Value> {
        let (s, _) = self.str_info(this).unwrap_or(("", 0));
        let pat = self.str_arg(args, 0, what)?;
        if let Some((_, compiled)) = self.patterns.iter().find(|(k, _)| &**k == pat) {
            return Ok(Value::Bool(compiled.is_match(s)));
        }
        let owned: Box<str> = pat.into();
        let compiled = Pattern::new(pat).map(|p| (p.is_match(s), p));
        self.compiled = true;
        let (matched, compiled) =
            compiled.map_err(|e| Flow::Error("SyntaxError", e.to_string()))?;
        if self.patterns.len() >= 32 {
            self.patterns.remove(0);
        }
        self.patterns.push((owned, compiled));
        Ok(Value::Bool(matched))
    }

    fn search(&self, id: BuiltinId, this: Value, args: &[Value], what: &str) -> Done<Value> {
        let (s, len) = self.str_info(this).unwrap_or(("", 0));
        let t = self.str_arg(args, 0, what)?;
        let default = if matches!(id, BuiltinId::StrEndsWith | BuiltinId::StrLastIndexOf) {
            f64::INFINITY
        } else {
            0.0
        };
        let pos = place(self.number(args, 1, default, what)?.max(0.0), len);
        let at = byte_at(s, len, pos);
        let (head, tail) = s.split_at_checked(at).unwrap_or((s, ""));
        let found = |at: Option<usize>| match at {
            Some(bytes) => count(chars_in(s, len, bytes)),
            None => Value::Number(-1.0),
        };
        Ok(match id {
            BuiltinId::StrStartsWith => Value::Bool(tail.starts_with(t)),
            BuiltinId::StrEndsWith => Value::Bool(head.ends_with(t)),
            BuiltinId::StrIncludes => Value::Bool(tail.contains(t)),
            BuiltinId::StrIndexOf => found(tail.find(t).map(|b| b + at)),
            _ => {
                let mut end = at.saturating_add(t.len()).min(s.len());
                while !s.is_char_boundary(end) {
                    end -= 1;
                }
                found(s.get(..end).and_then(|h| h.rfind(t)))
            }
        })
    }

    fn grow(&mut self, id: BuiltinId, this: Value, args: &[Value], what: &str) -> Done<Value> {
        let out = match id {
            BuiltinId::StrReplace | BuiltinId::StrReplaceAll => {
                let msg = if id == BuiltinId::StrReplace {
                    ".replace (a string, not a regex)"
                } else {
                    ".replaceAll (a string, not a regex)"
                };
                let (s, len) = self.str_info(this).unwrap_or(("", 0));
                let from = self.str_arg(args, 0, msg)?;
                let to = self.str_arg(args, 1, what)?;
                let hits = if from.is_empty() {
                    len + 1
                } else {
                    s.matches(from).count()
                };
                let times = if id == BuiltinId::StrReplace { 1 } else { hits };
                let need = s
                    .len()
                    .saturating_add(to.len().saturating_mul(times.min(hits)));
                self.room(need)?;
                let (s, _) = self.str_info(this).unwrap_or(("", 0));
                let from = self.str_arg(args, 0, msg)?;
                let to = self.str_arg(args, 1, what)?;
                s.replacen(from, to, times)
            }
            BuiltinId::StrPadStart | BuiltinId::StrPadEnd => {
                let want = place(self.number(args, 0, 0.0, what)?.max(0.0), usize::MAX >> 1);
                let fill = match arg(args, 1) {
                    Value::Undefined => " ",
                    _ => self.str_arg(args, 1, what)?,
                };
                let (_, len) = self.str_info(this).unwrap_or(("", 0));
                if want <= len || fill.is_empty() {
                    return Ok(this);
                }
                self.room(want.saturating_mul(4))?;
                let fill = match arg(args, 1) {
                    Value::Undefined => " ",
                    _ => self.str_arg(args, 1, what)?,
                };
                let (s, len) = self.str_info(this).unwrap_or(("", 0));
                let pad: String = fill.chars().cycle().take(want - len).collect();
                if id == BuiltinId::StrPadStart {
                    pad + s
                } else {
                    let mut out = String::with_capacity(s.len() + pad.len());
                    out.push_str(s);
                    out.push_str(&pad);
                    out
                }
            }
            _ => {
                let times = self.number(args, 0, 0.0, what)?;
                let Some(times) = crate::vm::index(times.trunc()).filter(|_| times >= 0.0) else {
                    return Err(Flow::Error(
                        "RangeError",
                        format!(
                            "repeat({}): give a count from 0",
                            crate::vm::number_text(times)
                        ),
                    ));
                };
                let s_len = self.str_info(this).map_or(0, |(s, _)| s.len());
                let need = s_len.saturating_mul(times);
                self.room(need)?;
                self.touch(need / 64)?;
                let (s, _) = self.str_info(this).unwrap_or(("", 0));
                s.repeat(times)
            }
        };
        self.string(out)
    }

    fn split(&mut self, this: Value, args: &[Value]) -> Done<Value> {
        let limit = match arg(args, 1) {
            Value::Undefined => usize::MAX,
            _ => place(
                self.number(args, 1, 0.0, ".split")?.max(0.0),
                usize::MAX >> 1,
            ),
        };
        let sep_arg = arg(args, 0);
        if sep_arg != Value::Undefined && self.str(sep_arg).is_none() {
            return type_error(format!(".split takes a string, not {}", self.a(sep_arg)));
        }
        if limit == 0 {
            return self.alloc(Cell::Array(Vec::new()));
        }
        let (s, len) = self.str_info(this).unwrap_or(("", 0));
        let ascii = len == s.len();
        let parts: Vec<Box<str>> = match sep_arg {
            Value::Undefined => vec![s.into()],
            v => match self.str(v) {
                Some("") => s
                    .chars()
                    .take(limit)
                    .map(|c| {
                        let mut buf = [0_u8; 4];
                        Box::<str>::from(c.encode_utf8(&mut buf))
                    })
                    .collect(),
                Some(sep) => {
                    let mut ch = sep.chars();
                    if let (Some(c), None) = (ch.next(), ch.next()) {
                        s.split(c).take(limit).map(Box::<str>::from).collect()
                    } else {
                        s.split(sep).take(limit).map(Box::<str>::from).collect()
                    }
                }
                None => return type_error(format!(".split takes a string, not {}", self.a(v))),
            },
        };
        let total: usize = parts.iter().map(|p| p.len()).sum();
        self.room(total.saturating_add(parts.len().saturating_mul(48)))?;
        let mut items = Vec::with_capacity(parts.len());
        for part in parts {
            let v = if ascii {
                self.ascii_string(part)?
            } else {
                self.string(part)?
            };
            items.push(v);
        }
        self.alloc(Cell::Array(items))
    }

    pub(crate) fn byte_values(&self, v: Value) -> Option<Vec<u8>> {
        match self.cell(v)? {
            Cell::Array(items) => items
                .iter()
                .map(|b| match b {
                    Value::Number(x) => crate::vm::index(*x).and_then(|b| u8::try_from(b).ok()),
                    _ => None,
                })
                .collect(),
            _ => None,
        }
    }
}
