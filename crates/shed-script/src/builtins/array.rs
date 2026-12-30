use std::cmp::Ordering;
use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use super::{BuiltinId, arg, nth, place};
use crate::Host;
use crate::value::{Cell, Handle, SLOT, Value};
use crate::vm::{Done, Run, count, full, type_error};

const FLAT_DEPTH: usize = 200;

impl<H: Host> Run<'_, H> {
    fn array(&self, handle: Handle) -> &[Value] {
        match self.heap.get(handle) {
            Some(Cell::Array(items)) => items,
            _ => &[],
        }
    }

    fn array_len(&self, handle: Handle) -> usize {
        self.array(handle).len()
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
        let numbers = |v: &Value| matches!(v, Value::Number(x) if !x.is_nan());
        let numeric = items.iter().all(numbers);
        if !numeric && !items.iter().all(|v| self.str(*v).is_some()) {
            return Ok(None);
        }
        let cost = len.saturating_mul(usize::try_from(len.ilog2().max(1)).unwrap_or(1));
        let has = |zero: f64| {
            let same = |v: &Value| matches!(v, Value::Number(x) if x.to_bits() == zero.to_bits());
            items.iter().any(same)
        };
        let ties_differ = !numeric || (has(0.0) && has(-0.0));
        if ties_differ {
            self.room(len.saturating_mul(SLOT))?;
        }
        self.touch(cost)?;
        let Some((items, _)) = self.heap.array_mut(handle) else {
            return Ok(None);
        };
        let mut sorted = mem::take(items);
        let order = |a: &Value, b: &Value| match (*a, *b) {
            (Value::Number(x), Value::Number(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            (a, b) => self.str(a).cmp(&self.str(b)),
        };
        if ties_differ {
            sorted.sort_by(order);
        } else {
            sorted.sort_unstable_by(order);
        }
        if let Some((items, _)) = self.heap.array_mut(handle) {
            *items = sorted;
        }
        Ok(Some(this))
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
                Ok(arg(self.array(handle), i))
            }
            BuiltinId::ArrPush => {
                self.touch(args.len())?;
                let len = self.heap.grow_array(handle, args, false).map_err(full)?;
                Ok(count(len.unwrap_or(0)))
            }
            BuiltinId::ArrPop => Ok(self
                .heap
                .take_array_elem(handle, false)
                .unwrap_or(Value::Undefined)),
            BuiltinId::ArrShift => {
                let len = self.array_len(handle);
                self.touch(len)?;
                Ok(self
                    .heap
                    .take_array_elem(handle, true)
                    .unwrap_or(Value::Undefined))
            }
            BuiltinId::ArrUnshift => {
                let len = self.array_len(handle);
                self.touch(len.saturating_add(args.len()))?;
                let grown = self.heap.grow_array(handle, args, true).map_err(full)?;
                Ok(count(grown.unwrap_or(len)))
            }
            BuiltinId::ArrReverse => {
                let len = self.array_len(handle);
                self.touch(len)?;
                if let Some((items, _)) = self.heap.array_mut(handle) {
                    items.reverse();
                }
                Ok(this)
            }
            BuiltinId::ArrToReversed => {
                let len = self.array_len(handle);
                self.touch(len)?;
                let mut out = self.array(handle).to_vec();
                out.reverse();
                self.alloc(Cell::Array(out))
            }
            BuiltinId::ArrFill => {
                let len = self.array_len(handle);
                let from = place(self.number(args, 1, 0.0, ".fill")?, len);
                let to = place(self.number(args, 2, f64::INFINITY, ".fill")?, len);
                self.touch(to.saturating_sub(from))?;
                if let Some((items, _)) = self.heap.array_mut(handle)
                    && let Some(span) = items.get_mut(from..to)
                {
                    span.fill(arg(args, 0));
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
                let items = self.array(handle).to_vec();
                self.touch(len)?;
                let mut out = Vec::with_capacity(len);
                self.flatten(&items, depth, &mut out)?;
                self.touch(out.len())?;
                self.alloc(Cell::Array(out))
            }
            _ => {
                let items = self.array(handle).to_vec();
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
        let out = self.array(handle).get(from..end).unwrap_or_default();
        self.alloc(Cell::Array(out.to_vec()))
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
        out.extend_from_slice(self.array(handle));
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
        let items = self.array(handle);
        let texts = items.iter().filter_map(|v| self.str(*v));
        let est = texts.fold(sep.len().saturating_mul(len - 1), |sum, s| {
            sum.saturating_add(s.len())
        });
        self.room(est)?;
        let mut out = String::with_capacity(est);
        for (i, v) in items.iter().enumerate() {
            if i > 0 {
                out.push_str(sep);
            }
            if !matches!(v, Value::Undefined | Value::Null) {
                self.write_text(&mut out, *v)?;
                if out.len() > est {
                    self.room(out.len())?;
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
            Some(place(self.number(args, 1, 0.0, id.name())?, len))
        };
        let items = self.array(handle);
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
        let what = id.name();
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
            _ => {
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
