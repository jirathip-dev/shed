use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use super::{BuiltinId, arg, nth, place};
use crate::Host;
use crate::value::{Cell, Handle, SLOT, Value};
use crate::vm::{Done, Flow, Run, count, full, type_error};

const FLAT_DEPTH: usize = 200;

fn array_what(id: BuiltinId) -> &'static str {
    match id {
        BuiltinId::ArrAt => ".at",
        BuiltinId::ArrSlice => ".slice",
        BuiltinId::ArrIncludes => ".includes",
        BuiltinId::ArrIndexOf => ".indexOf",
        BuiltinId::ArrLastIndexOf => ".lastIndexOf",
        BuiltinId::ArrFlat => ".flat",
        BuiltinId::ArrFill => ".fill",
        _ => ".array",
    }
}

fn object_what(id: BuiltinId) -> &'static str {
    match id {
        BuiltinId::ObjectKeys => "Object.keys",
        BuiltinId::ObjectValues => "Object.values",
        BuiltinId::ObjectEntries => "Object.entries",
        BuiltinId::ObjectFromEntries => "Object.fromEntries",
        BuiltinId::ObjectAssign => "Object.assign",
        BuiltinId::ObjectHasOwn => "Object.hasOwn",
        _ => "Object",
    }
}

impl<H: Host> Run<'_, H> {
    fn array_len(&self, handle: Handle) -> usize {
        match self.heap.get(handle) {
            Some(Cell::Array(items)) => items.len(),
            _ => 0,
        }
    }

    pub(crate) fn try_native_sort(&mut self, this: Value) -> Done<Option<Value>> {
        let Some(handle) = this.handle() else {
            return Ok(None);
        };
        let Some(Cell::Array(items)) = self.heap.get(handle) else {
            return Ok(None);
        };
        let len = items.len();
        if len <= 1 {
            return Ok(Some(this));
        }
        let all_nums = items
            .iter()
            .all(|v| matches!(v, Value::Number(x) if !x.is_nan()));
        if all_nums {
            let cost = len.saturating_mul(usize::try_from(len.ilog2().max(1)).unwrap_or(1));
            self.touch(cost)?;
            if let Some(Cell::Array(items)) = self.heap.cell_mut(handle) {
                items.sort_by(|a, b| match (a, b) {
                    (Value::Number(x), Value::Number(y)) => {
                        if x < y {
                            Ordering::Less
                        } else if y < x {
                            Ordering::Greater
                        } else {
                            Ordering::Equal
                        }
                    }
                    _ => Ordering::Equal,
                });
            }
            return Ok(Some(this));
        }
        let all_strs = items.iter().all(|v| self.str(*v).is_some());
        if all_strs {
            let cost = len.saturating_mul(usize::try_from(len.ilog2().max(1)).unwrap_or(1));
            self.touch(cost)?;
            let mut sorted = match self.heap.get(handle) {
                Some(Cell::Array(items)) => items.clone(),
                _ => return Ok(None),
            };
            sorted.sort_by(|a, b| {
                let sa = self.str(*a).unwrap_or_default();
                let sb = self.str(*b).unwrap_or_default();
                sa.cmp(sb)
            });
            if let Some(Cell::Array(items)) = self.heap.cell_mut(handle) {
                *items = sorted;
            }
            return Ok(Some(this));
        }
        Ok(None)
    }

    pub(crate) fn array_method(
        &mut self,
        id: BuiltinId,
        this: Value,
        args: &[Value],
    ) -> Done<Value> {
        let Some(handle) = this.handle() else {
            return Ok(Value::Undefined);
        };
        match id {
            BuiltinId::ArrAt => {
                let len = self.array_len(handle);
                let x = self.number(args, 0, 0.0, ".at")?;
                let Some(i) = nth(x, len) else {
                    return Ok(Value::Undefined);
                };
                Ok(match self.heap.get(handle) {
                    Some(Cell::Array(items)) => items.get(i).copied().unwrap_or(Value::Undefined),
                    _ => Value::Undefined,
                })
            }
            BuiltinId::ArrPush => {
                self.touch(args.len())?;
                let len = self
                    .heap
                    .extend_len(handle, args)
                    .map_err(full)?
                    .unwrap_or(0);
                Ok(count(len))
            }
            BuiltinId::ArrPop => Ok(self.heap.pop_array(handle).unwrap_or(Value::Undefined)),
            BuiltinId::ArrShift => {
                let len = self.array_len(handle);
                self.touch(len)?;
                Ok(self.heap.shift_array(handle).unwrap_or(Value::Undefined))
            }
            BuiltinId::ArrUnshift => {
                let len = self.array_len(handle);
                self.touch(len.saturating_add(args.len()))?;
                let new_len = self
                    .heap
                    .unshift_array(handle, args)
                    .map_err(full)?
                    .unwrap_or(len);
                Ok(count(new_len))
            }
            BuiltinId::ArrReverse => {
                let len = self.array_len(handle);
                self.touch(len)?;
                self.heap.reverse_array(handle);
                Ok(this)
            }
            BuiltinId::ArrToReversed => {
                let len = self.array_len(handle);
                self.touch(len)?;
                let mut out = match self.heap.get(handle) {
                    Some(Cell::Array(items)) => items.clone(),
                    _ => Vec::new(),
                };
                out.reverse();
                self.alloc(Cell::Array(out))
            }
            BuiltinId::ArrFill => {
                let len = self.array_len(handle);
                let from = place(self.number(args, 1, 0.0, ".fill")?, len);
                let to = place(self.number(args, 2, f64::INFINITY, ".fill")?, len);
                self.touch(to.saturating_sub(from))?;
                if from < to {
                    self.heap.fill_array(handle, arg(args, 0), from, to);
                }
                Ok(this)
            }
            BuiltinId::ArrSlice => self.array_slice(handle, args),
            BuiltinId::ArrConcat => self.array_concat(handle, args),
            BuiltinId::ArrJoin => self.join(handle, args),
            BuiltinId::ArrIncludes | BuiltinId::ArrIndexOf | BuiltinId::ArrLastIndexOf => {
                self.find_item(id, handle, args)
            }
            BuiltinId::ArrFlat => {
                let len = self.array_len(handle);
                let depth = place(self.number(args, 0, 1.0, ".flat")?.max(0.0), FLAT_DEPTH);
                let items = match self.heap.get(handle) {
                    Some(Cell::Array(items)) => items.clone(),
                    _ => Vec::new(),
                };
                self.touch(len)?;
                let mut out = Vec::with_capacity(len);
                self.flatten(&items, depth, &mut out)?;
                self.touch(out.len())?;
                self.alloc(Cell::Array(out))
            }
            _ => {
                let items = match self.heap.get(handle) {
                    Some(Cell::Array(items)) => items.clone(),
                    _ => Vec::new(),
                };
                self.touch(items.len())?;
                let mut pairs = Vec::with_capacity(items.len());
                for (i, v) in items.into_iter().enumerate() {
                    pairs.push(self.alloc(Cell::Array(vec![count(i), v]))?);
                }
                self.alloc(Cell::Array(pairs))
            }
        }
    }

    fn array_slice(&mut self, handle: Handle, args: &[Value]) -> Done<Value> {
        let len = self.array_len(handle);
        let from = place(self.number(args, 0, 0.0, ".slice")?, len);
        let to = place(self.number(args, 1, f64::INFINITY, ".slice")?, len);
        let end = to.max(from);
        let slice_len = end.saturating_sub(from);
        self.touch(slice_len)?;
        self.room(slice_len.saturating_mul(SLOT))?;
        let out = match self.heap.get(handle) {
            Some(Cell::Array(items)) => items.get(from..end).unwrap_or_default().to_vec(),
            _ => Vec::new(),
        };
        self.alloc(Cell::Array(out))
    }

    fn array_concat(&mut self, handle: Handle, args: &[Value]) -> Done<Value> {
        let mut total = self.array_len(handle);
        for v in args {
            total = total.saturating_add(match self.cell(*v) {
                Some(Cell::Array(more)) => more.len(),
                _ => 1,
            });
        }
        self.touch(total)?;
        self.room(total.saturating_mul(SLOT))?;
        let mut out = Vec::with_capacity(total);
        if let Some(Cell::Array(items)) = self.heap.get(handle) {
            out.extend_from_slice(items);
        }
        for v in args {
            match self.cell(*v) {
                Some(Cell::Array(more)) => out.extend_from_slice(more),
                _ => out.push(*v),
            }
        }
        self.alloc(Cell::Array(out))
    }

    fn join(&mut self, handle: Handle, args: &[Value]) -> Done<Value> {
        let sep_owned: Option<Box<str>> = match arg(args, 0) {
            Value::Undefined => None,
            _ => Some(self.str_arg(args, 0, ".join")?.into()),
        };
        let sep = sep_owned.as_deref().unwrap_or(",");
        let len = self.array_len(handle);
        self.touch(len)?;
        if len == 0 {
            return self.string("");
        }
        let Some(Cell::Array(items)) = self.heap.get(handle) else {
            return self.string("");
        };
        let mut est = sep.len().saturating_mul(len.saturating_sub(1));
        let mut all_simple = true;
        for v in items {
            match v {
                Value::Undefined | Value::Null => {}
                _ => match self.str(*v) {
                    Some(s) => est = est.saturating_add(s.len()),
                    None => {
                        all_simple = false;
                    }
                },
            }
        }
        self.room(est)?;
        let mut out = String::with_capacity(est);
        if all_simple {
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(sep);
                }
                if let Some(s) = self.str(*v) {
                    out.push_str(s);
                }
            }
        } else {
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(sep);
                }
                if !matches!(v, Value::Undefined | Value::Null) {
                    self.write_text(&mut out, *v)
                        .map_err(|m| Flow::Error("TypeError", m))?;
                    if out.len() > est {
                        self.room(out.len())?;
                    }
                }
            }
        }
        let bytes = out.len();
        self.room(bytes)?;
        self.touch(bytes / 64)?;
        self.string(out)
    }

    fn find_item(&mut self, id: BuiltinId, handle: Handle, args: &[Value]) -> Done<Value> {
        let len = self.array_len(handle);
        self.touch(len)?;
        let want = arg(args, 0);
        let is_includes = id == BuiltinId::ArrIncludes;
        let bound = if id == BuiltinId::ArrLastIndexOf {
            let to = self.number(args, 1, f64::INFINITY, ".lastIndexOf")?;
            match nth(to, len) {
                Some(to) => Some(to.min(len.saturating_sub(1))),
                None if to >= 0.0 => len.checked_sub(1),
                None => None,
            }
        } else {
            Some(place(self.number(args, 1, 0.0, array_what(id))?, len))
        };
        let Some(Cell::Array(items)) = self.heap.get(handle) else {
            return Ok(if is_includes {
                Value::Bool(false)
            } else {
                Value::Number(-1.0)
            });
        };
        let same = |v: &Value| {
            self.same(*v, want)
                || (is_includes
                    && matches!((v, want), (Value::Number(a), Value::Number(b)) if a.is_nan() && b.is_nan()))
        };
        let found = if id == BuiltinId::ArrLastIndexOf {
            bound
                .and_then(|to| items.get(..=to))
                .and_then(|head| head.iter().rposition(same))
        } else {
            let from = bound.unwrap_or(len);
            items
                .get(from..)
                .and_then(|tail| tail.iter().position(same))
                .map(|i| i + from)
        };
        Ok(match (is_includes, found) {
            (true, found) => Value::Bool(found.is_some()),
            (false, Some(i)) => count(i),
            _ => Value::Number(-1.0),
        })
    }

    fn flatten(&mut self, items: &[Value], depth: usize, out: &mut Vec<Value>) -> Done {
        for v in items {
            match self.cell(*v) {
                Some(Cell::Array(inner)) if depth > 0 => {
                    let inner = inner.clone();
                    self.touch(inner.len())?;
                    self.flatten(&inner, depth - 1, out)?;
                }
                _ => out.push(*v),
            }
        }
        Ok(())
    }

    fn fields(&mut self, v: Value, what: &str) -> Done<Vec<(Arc<str>, Value)>> {
        let fields = match self.cell(v) {
            Some(Cell::Object(fields)) => fields.clone(),
            Some(Cell::Array(items)) => items
                .iter()
                .enumerate()
                .map(|(i, v)| (Arc::from(i.to_string()), *v))
                .collect(),
            _ => return type_error(format!("{what} takes an object, not {}", self.a(v))),
        };
        self.touch(fields.len())?;
        Ok(fields)
    }

    pub(crate) fn object_call(&mut self, id: BuiltinId, args: &[Value]) -> Done<Value> {
        let what = object_what(id);
        let v = arg(args, 0);
        match id {
            BuiltinId::ObjectKeys | BuiltinId::ObjectValues | BuiltinId::ObjectEntries => {
                let fields = self.fields(v, what)?;
                let mut out = Vec::with_capacity(fields.len());
                for (key, val) in fields {
                    let item = if id == BuiltinId::ObjectValues {
                        val
                    } else {
                        self.string(&*key)?
                    };
                    out.push(if id == BuiltinId::ObjectEntries {
                        self.alloc(Cell::Array(vec![item, val]))?
                    } else {
                        item
                    });
                }
                self.alloc(Cell::Array(out))
            }
            BuiltinId::ObjectFromEntries => self.object_from_entries(v),
            BuiltinId::ObjectAssign => {
                if !matches!(self.cell(v), Some(Cell::Object(_))) {
                    return type_error(format!("Object.assign takes an object, not {}", self.a(v)));
                }
                for from in args.iter().skip(1) {
                    if matches!(from, Value::Undefined | Value::Null) {
                        continue;
                    }
                    for (key, field) in self.fields(*from, what)? {
                        self.field(v, &key, field)?;
                    }
                }
                Ok(v)
            }
            BuiltinId::ObjectHasOwn => {
                let key = self.key(arg(args, 1))?;
                match (v, self.cell(v)) {
                    (Value::Ref(h), Some(Cell::Object(_))) => {
                        Ok(Value::Bool(self.heap.has_field(h, &key)))
                    }
                    (_, Some(Cell::Array(items))) => {
                        let has = key
                            .parse::<usize>()
                            .ok()
                            .is_some_and(|i| i < items.len() && i.to_string() == *key);
                        Ok(Value::Bool(has))
                    }
                    _ => type_error(format!("Object.hasOwn takes an object, not {}", self.a(v))),
                }
            }
            _ => Err(Flow::Error(
                "TypeError",
                format!("{what} is not a function"),
            )),
        }
    }

    fn object_from_entries(&mut self, v: Value) -> Done<Value> {
        let mut fields: Vec<(Arc<str>, Value)> = Vec::new();
        let mut index: Option<HashMap<Arc<str>, usize>> = None;
        for pair in self.items(v)? {
            let (key, val) = match self.cell(pair) {
                Some(Cell::Array(kv)) => (kv.first().copied(), kv.get(1).copied()),
                _ => (None, None),
            };
            let key = self.key(key.unwrap_or(Value::Undefined))?;
            let val = val.unwrap_or(Value::Undefined);
            if let Some(map) = index.as_mut() {
                if let Some(&idx) = map.get(&key) {
                    if let Some((_, old)) = fields.get_mut(idx) {
                        *old = val;
                    }
                } else {
                    let idx = fields.len();
                    map.insert(Arc::clone(&key), idx);
                    fields.push((key, val));
                }
            } else if let Some((_, old)) = fields.iter_mut().find(|(k, _)| *k == key) {
                *old = val;
            } else {
                fields.push((key, val));
                if fields.len() >= 32 {
                    let mut map = HashMap::with_capacity(fields.len());
                    for (idx, (k, _)) in fields.iter().enumerate() {
                        map.insert(Arc::clone(k), idx);
                    }
                    index = Some(map);
                }
            }
        }
        self.touch(fields.len())?;
        self.alloc(Cell::Object(fields))
    }
}
