use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use crate::value::{Cell, Handle, SLOT, Value};

const MIN_TRIGGER: usize = 1 << 20;
const CHUNK: usize = 4096;
const INDEX_THRESHOLD: usize = 32;

/// Why the heap would not grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    Collect,
    Memory,
}

/// What the collector has done over the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeapCounts {
    /// The most bytes that were live after a sweep.
    pub peak_bytes: usize,
    /// Collections finished.
    pub collections: u64,
    /// The units of work (cells, slots and fields visited) of the largest collection.
    pub largest_collection: u64,
}

#[derive(Debug)]
struct Slot {
    cell: Option<Cell>,
    bytes: usize,
    char_len: u32,
    black: bool,
    indexed: bool,
}

#[derive(Debug, Default)]
enum Phase {
    #[default]
    Idle,
    Mark(Vec<(Handle, usize)>),
    Sweep(usize, usize),
}

fn cell_char_len(cell: &Cell) -> u32 {
    match cell {
        Cell::Str(s) if s.is_ascii() => u32::try_from(s.len()).unwrap_or(u32::MAX),
        Cell::Str(s) => u32::try_from(s.chars().count()).unwrap_or(u32::MAX),
        _ => 0,
    }
}

type Index = HashMap<Arc<str>, usize>;

fn build_index(fields: &[(Arc<str>, Value)]) -> Index {
    let keys = fields.iter().map(|(key, _)| Arc::clone(key));
    keys.zip(0..).collect()
}

fn index_of(cell: &Cell) -> Option<Index> {
    match cell {
        Cell::Object(fields) if fields.len() >= INDEX_THRESHOLD => Some(build_index(fields)),
        _ => None,
    }
}

/// The arena: cells by handle, every byte counted, collected only through [`Heap::collect`].
#[derive(Debug, Default)]
pub struct Heap {
    slots: Vec<Vec<Slot>>,
    free: Vec<usize>,
    object_maps: HashMap<usize, Index>,
    limit: usize,
    live: usize,
    since: usize,
    swept: bool,
    black: bool,
    phase: Phase,
    work: u64,
    counts: HeapCounts,
}

impl Heap {
    /// An empty heap that holds at most `limit` bytes of live cells.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            swept: true,
            ..Self::default()
        }
    }

    /// The bytes held: exact after a sweep, the live ones plus all allocated since otherwise.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.live.saturating_add(self.since)
    }

    /// What the collector has done.
    #[must_use]
    pub fn counts(&self) -> HeapCounts {
        self.counts
    }

    /// A collection runs: the script's code waits until [`Heap::collect`] finishes it.
    #[must_use]
    pub fn collecting(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// The bytes allocated since the last sweep passed what it left live (at least 1 MiB): start one.
    #[must_use]
    pub fn wants_collection(&self) -> bool {
        self.since >= self.live.max(MIN_TRIGGER)
    }

    /// The cell behind a handle.
    #[inline]
    #[must_use]
    pub fn get(&self, handle: Handle) -> Option<&Cell> {
        self.slot(handle)?.cell.as_ref()
    }

    pub(crate) fn str_info(&self, handle: Handle) -> Option<(&str, usize)> {
        let slot = self.slot(handle)?;
        let Cell::Str(text) = slot.cell.as_ref()? else {
            return None;
        };
        let len = if slot.char_len == u32::MAX {
            text.chars().count()
        } else {
            usize::try_from(slot.char_len).unwrap_or(text.len())
        };
        Some((text, len))
    }

    pub(crate) fn get_field(&self, object: Handle, name: &str) -> Option<Value> {
        let slot = self.slot(object)?;
        let Cell::Object(fields) = slot.cell.as_ref()? else {
            return None;
        };
        if slot.indexed {
            let idx = *self.object_maps.get(&object.0)?.get(name)?;
            return fields.get(idx).map(|(_, v)| *v);
        }
        fields.iter().find(|(k, _)| &**k == name).map(|(_, v)| *v)
    }

    pub(crate) fn has_field(&self, object: Handle, name: &str) -> bool {
        self.get_field(object, name).is_some()
    }

    /// Allocates a new cell on the heap, returning its handle.
    pub fn alloc(&mut self, cell: Cell) -> Result<Handle, Full> {
        let char_len = cell_char_len(&cell);
        self.alloc_with_len(cell, char_len)
    }

    pub(crate) fn alloc_ascii_str(&mut self, text: Box<str>) -> Result<Handle, Full> {
        let char_len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        self.alloc_with_len(Cell::Str(text), char_len)
    }

    fn alloc_with_len(&mut self, cell: Cell, char_len: u32) -> Result<Handle, Full> {
        let bytes = cell.bytes();
        self.reserve(bytes)?;
        let map = index_of(&cell);
        let slot = Slot {
            cell: Some(cell),
            bytes,
            char_len,
            black: self.black,
            indexed: map.is_some(),
        };
        let at = if let Some(at) = self.free.pop() {
            if let Some(free) = self.entry(at) {
                *free = slot;
            }
            at
        } else {
            if self.slots.last().is_none_or(|chunk| chunk.len() == CHUNK) {
                self.slots.push(Vec::with_capacity(CHUNK));
            }
            let full = self.slots.len().saturating_sub(1).saturating_mul(CHUNK);
            let last = self.slots.last_mut().map_or(0, |chunk| {
                chunk.push(slot);
                chunk.len()
            });
            full.saturating_add(last).saturating_sub(1)
        };
        if let Some(map) = map {
            self.object_maps.insert(at, map);
        }
        Ok(Handle(at))
    }

    /// Appends one value to an array cell.
    pub fn push(&mut self, array: Handle, value: Value) -> Result<bool, Full> {
        self.extend(array, &[value])
    }

    /// Appends a slice of values to an array cell.
    pub fn extend(&mut self, array: Handle, values: &[Value]) -> Result<bool, Full> {
        Ok(self.grow_array(array, values, false)?.is_some())
    }

    pub(crate) fn array_mut(&mut self, array: Handle) -> Option<(&mut Vec<Value>, &mut usize)> {
        let slot = self.slot_mut(array)?;
        match slot.cell.as_mut()? {
            Cell::Array(items) => Some((items, &mut slot.bytes)),
            _ => None,
        }
    }

    pub(crate) fn grow_array(
        &mut self,
        array: Handle,
        values: &[Value],
        prepend: bool,
    ) -> Result<Option<usize>, Full> {
        if !matches!(self.get(array), Some(Cell::Array(_))) {
            return Ok(None);
        }
        let grow = values.len().saturating_mul(SLOT);
        self.reserve(grow)?;
        Ok(self.array_mut(array).map(|(items, bytes)| {
            if prepend {
                items.splice(0..0, values.iter().copied());
            } else {
                items.extend_from_slice(values);
            }
            *bytes = bytes.saturating_add(grow);
            items.len()
        }))
    }

    pub(crate) fn take_array_elem(&mut self, array: Handle, first: bool) -> Option<Value> {
        let (items, bytes) = self.array_mut(array)?;
        let v = if first && !items.is_empty() {
            items.remove(0)
        } else {
            items.pop()?
        };
        *bytes = bytes.saturating_sub(SLOT);
        self.live = self.live.saturating_sub(SLOT);
        Some(v)
    }

    pub(crate) fn cell_mut(&mut self, handle: Handle) -> Option<&mut Cell> {
        self.slot_mut(handle)?.cell.as_mut()
    }

    /// Sets or inserts a named field on an object cell.
    pub fn set_field(
        &mut self,
        object: Handle,
        key: &Arc<str>,
        value: Value,
    ) -> Result<bool, Full> {
        let Some(slot) = self.slot(object) else {
            return Ok(false);
        };
        let Some(Cell::Object(fields)) = slot.cell.as_ref() else {
            return Ok(false);
        };
        let existing = if slot.indexed {
            let map = self.object_maps.get(&object.0);
            map.and_then(|map| map.get(key.as_ref()).copied())
        } else {
            fields.iter().position(|(name, _)| name == key)
        };
        let grow = match existing {
            Some(_) => 0,
            None => key.len().saturating_add(SLOT),
        };
        self.reserve(grow)?;
        let Some(slot) = self.entry(object.0) else {
            return Ok(false);
        };
        let Some(Cell::Object(fields)) = slot.cell.as_mut() else {
            return Ok(false);
        };
        if let Some((_, old)) = existing.and_then(|at| fields.get_mut(at)) {
            *old = value;
            return Ok(true);
        }
        fields.push((Arc::clone(key), value));
        slot.bytes = slot.bytes.saturating_add(grow);
        let at = fields.len() - 1;
        if slot.indexed {
            if let Some(map) = self.object_maps.get_mut(&object.0) {
                map.insert(Arc::clone(key), at);
            }
        } else if fields.len() >= INDEX_THRESHOLD {
            slot.indexed = true;
            let map = build_index(fields);
            self.object_maps.insert(object.0, map);
        }
        Ok(true)
    }

    /// Advances an incremental mark-and-sweep collection by up to `units` work units.
    pub fn collect(&mut self, roots: &[Handle], units: u64) -> u64 {
        if let Phase::Idle = self.phase {
            self.black = !self.black;
            self.work = 0;
            let mut stack = Vec::new();
            for &root in roots {
                if self.shade(root) {
                    stack.push((root, 0));
                }
            }
            self.phase = Phase::Mark(stack);
        }
        let mut used = 0;
        while used < units {
            match mem::take(&mut self.phase) {
                Phase::Idle => break,
                Phase::Mark(mut stack) => {
                    self.phase = if self.mark(&mut stack, units, &mut used) {
                        Phase::Sweep(0, 0)
                    } else {
                        Phase::Mark(stack)
                    };
                }
                Phase::Sweep(at, live) => self.sweep(at, live, units, &mut used),
            }
        }
        self.work = self.work.saturating_add(used);
        used
    }

    fn mark(&mut self, stack: &mut Vec<(Handle, usize)>, units: u64, used: &mut u64) -> bool {
        let mut buf = [Handle(0); 64];
        while *used < units {
            let Some((handle, mut at)) = stack.pop() else {
                return true;
            };
            loop {
                let budget = usize::try_from(units - *used).unwrap_or(usize::MAX);
                if budget == 0 {
                    stack.push((handle, at));
                    return false;
                }
                let Some(cell) = self.get(handle) else {
                    break;
                };
                let (scanned, found, more) = cell.scan_children(at, budget, &mut buf);
                *used += u64::try_from(scanned).unwrap_or(u64::MAX);
                at += scanned;
                for &child in buf.get(..found).unwrap_or_default() {
                    if self.shade(child) {
                        stack.push((child, 0));
                    }
                }
                if !more {
                    break;
                }
            }
        }
        stack.is_empty()
    }

    #[inline]
    fn shade(&mut self, handle: Handle) -> bool {
        let black = self.black;
        let Some(slot) = self.slot_mut(handle) else {
            return false;
        };
        if slot.black == black {
            return false;
        }
        slot.black = black;
        !matches!(slot.cell, Some(Cell::Str(_) | Cell::HostPath(_)))
    }

    fn sweep(&mut self, mut at: usize, mut live: usize, units: u64, used: &mut u64) {
        let black = self.black;
        while *used < units {
            let chunk_idx = at / CHUNK;
            let offset = at % CHUNK;
            let Some(chunk) = self.slots.get_mut(chunk_idx) else {
                self.finish_sweep(live, *used);
                return;
            };
            if offset >= chunk.len() {
                self.finish_sweep(live, *used);
                return;
            }
            let budget = usize::try_from(units - *used).unwrap_or(usize::MAX);
            let take = (chunk.len() - offset).min(budget);
            let base = chunk_idx.saturating_mul(CHUNK).saturating_add(offset);
            for (i, entry) in chunk
                .get_mut(offset..offset + take)
                .unwrap_or_default()
                .iter_mut()
                .enumerate()
            {
                if entry.cell.is_some() {
                    if entry.black == black {
                        live = live.saturating_add(entry.bytes);
                    } else {
                        let slot_at = base + i;
                        entry.cell = None;
                        entry.bytes = 0;
                        if entry.indexed {
                            entry.indexed = false;
                            self.object_maps.remove(&slot_at);
                        }
                        self.free.push(slot_at);
                    }
                }
            }
            *used += u64::try_from(take).unwrap_or(u64::MAX);
            at += take;
        }
        self.phase = Phase::Sweep(at, live);
    }

    fn finish_sweep(&mut self, live: usize, used: u64) {
        self.live = live;
        self.since = 0;
        self.swept = true;
        self.counts.peak_bytes = self.counts.peak_bytes.max(live);
        self.counts.collections += 1;
        self.counts.largest_collection = self
            .counts
            .largest_collection
            .max(self.work.saturating_add(used));
        self.phase = Phase::Idle;
    }

    /// Checks whether `bytes` can be reserved without exceeding the memory limit.
    pub fn fits(&self, bytes: usize) -> Result<(), Full> {
        if self.collecting() {
            return Err(Full::Collect);
        }
        if self.bytes().saturating_add(bytes) > self.limit {
            return Err(if self.swept {
                Full::Memory
            } else {
                Full::Collect
            });
        }
        Ok(())
    }

    /// Replaces the cell at `handle` with `cell`.
    pub fn put(&mut self, handle: Handle, cell: Cell) -> Result<bool, Full> {
        let Some(old) = self.slot(handle).map(|slot| slot.bytes) else {
            return Ok(false);
        };
        let bytes = cell.bytes();
        self.reserve(bytes.saturating_sub(old))?;
        let char_len = cell_char_len(&cell);
        let map = index_of(&cell);
        let mut had_index = false;
        if let Some(slot) = self.slot_mut(handle) {
            had_index = slot.indexed;
            slot.cell = Some(cell);
            slot.bytes = bytes;
            slot.char_len = char_len;
            slot.indexed = map.is_some();
        }
        if let Some(map) = map {
            self.object_maps.insert(handle.0, map);
        } else if had_index {
            self.object_maps.remove(&handle.0);
        }
        Ok(true)
    }

    fn reserve(&mut self, bytes: usize) -> Result<(), Full> {
        self.fits(bytes)?;
        self.since = self.since.saturating_add(bytes);
        self.swept = false;
        Ok(())
    }

    #[inline]
    fn entry(&mut self, at: usize) -> Option<&mut Slot> {
        self.slots.get_mut(at / CHUNK)?.get_mut(at % CHUNK)
    }

    #[inline]
    fn slot(&self, handle: Handle) -> Option<&Slot> {
        let slot = self.slots.get(handle.0 / CHUNK)?.get(handle.0 % CHUNK)?;
        slot.cell.is_some().then_some(slot)
    }

    #[inline]
    fn slot_mut(&mut self, handle: Handle) -> Option<&mut Slot> {
        self.entry(handle.0).filter(|slot| slot.cell.is_some())
    }
}
