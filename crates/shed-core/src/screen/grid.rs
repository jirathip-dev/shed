use std::collections::VecDeque;

use super::paint::{line_text, write_line};
use super::{Pen, Report, Size};
use crate::redact::Wrap;

pub(super) fn chars(glyph: &Glyph) -> impl Iterator<Item = char> + '_ {
    glyph.iter().copied().filter(|&c| c != '\0')
}

type Glyph = [char; 4];
pub(super) const TAIL: Glyph = ['\0'; 4];
pub(super) type Cell = (Glyph, Pen);
pub(super) fn glyph(c: char) -> Glyph {
    [c, '\0', '\0', '\0']
}
pub(super) fn space() -> Cell {
    (glyph(' '), Pen::default())
}
pub(super) type Cells = Vec<Vec<Cell>>;

fn loose(wrap: &mut Wrap) {
    if *wrap == Wrap::Soft {
        *wrap = Wrap::Loose;
    }
}

fn harden(wrap: &mut Wrap) {
    *wrap = Wrap::Hard;
}

fn reach(line: &mut Vec<Cell>, len: usize) {
    if line.len() < len {
        line.resize(len, space());
    }
}

pub(super) struct Grid {
    pub(super) rows: usize,
    pub(super) cols: usize,
    pub(super) cells: Cells,
    pub(super) wraps: Vec<Wrap>,
    pub(super) row: usize,
    pub(super) col: usize,
    pub(super) wrap_next: bool,
    pub(super) top: usize,
    pub(super) bottom: usize,
    pub(super) saved: (usize, usize),
    pub(super) history: VecDeque<u8>,
    pub(super) lens: VecDeque<usize>,
    pub(super) soft: VecDeque<Wrap>,
    pub(super) scrolled: u64,
    pub(super) line: String,
    pub(super) limit: (usize, usize),
    pub(super) primary: Option<(Cells, (usize, usize))>,
    pub(super) primary_wraps: Vec<Wrap>,
    pub(super) replies: Vec<u8>,
    pub(super) answered: bool,
    pub(super) reports: Vec<Report>,
    pub(super) pen: Pen,
    pub(super) paste: bool,
}

impl Grid {
    pub(super) fn new(size: Size, limit: (usize, usize)) -> Self {
        let (rows, cols) = (usize::from(size.rows.max(1)), usize::from(size.cols.max(1)));
        Self {
            rows,
            cols,
            cells: vec![Vec::new(); rows],
            wraps: vec![Wrap::Hard; rows],
            row: 0,
            col: 0,
            wrap_next: false,
            top: 0,
            bottom: rows - 1,
            saved: (0, 0),
            history: VecDeque::new(),
            lens: VecDeque::new(),
            soft: VecDeque::new(),
            scrolled: 0,
            line: String::new(),
            limit,
            primary: None,
            primary_wraps: Vec::new(),
            replies: Vec::new(),
            answered: false,
            reports: Vec::new(),
            pen: Pen::default(),
            paste: false,
        }
    }

    pub(super) fn size(&self) -> Size {
        let clamp = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        Size {
            rows: clamp(self.rows),
            cols: clamp(self.cols),
        }
    }

    pub(super) fn scrollback_tail(&self, count: usize) -> Vec<String> {
        self.scrollback_range(self.lens.len().saturating_sub(count), self.lens.len())
    }

    pub(super) fn scrollback_range(&self, start_line: usize, end_line: usize) -> Vec<String> {
        let end_line = end_line.min(self.lens.len());
        let start_line = start_line.min(end_line);
        let take = end_line - start_line;
        if take == 0 {
            return Vec::new();
        }
        let tail_bytes: usize = self.lens.iter().skip(start_line).sum();
        let mut at = self.history.len().saturating_sub(tail_bytes);
        let (head, tail) = self.history.as_slices();
        let mut out = Vec::with_capacity(take);
        for &len in self.lens.iter().skip(start_line).take(take) {
            let line = if at + len <= head.len() {
                let slice = head.get(at..at + len).unwrap_or_default();
                String::from_utf8_lossy(slice).into_owned()
            } else if at >= head.len() {
                let offset = at - head.len();
                let slice = tail.get(offset..offset + len).unwrap_or_default();
                String::from_utf8_lossy(slice).into_owned()
            } else {
                let mut buf = Vec::with_capacity(len);
                let first = head.get(at..).unwrap_or_default();
                buf.extend_from_slice(first);
                let rem = len.saturating_sub(first.len());
                buf.extend_from_slice(tail.get(..rem).unwrap_or_default());
                String::from_utf8(buf)
                    .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
            };
            at += len;
            out.push(line);
        }
        out
    }

    pub(super) fn visible(&self) -> Vec<String> {
        self.cells.iter().map(|r| line_text(r)).collect()
    }

    fn blank(&self) -> Vec<Cell> {
        Vec::with_capacity(self.cols)
    }

    fn part(&mut self, row: usize) {
        let above = match row.checked_sub(1) {
            Some(above) => self.wraps.get_mut(above),
            None if self.primary.is_none() => self.soft.back_mut(),
            None => None,
        };
        above.into_iter().for_each(harden);
    }

    fn loosen(&mut self, row: usize) {
        self.wraps.iter_mut().skip(row).take(1).for_each(loose);
    }

    fn overwrite(&mut self, row: usize) {
        match row.checked_sub(1) {
            Some(above) => self.loosen(above),
            None => self.part(row),
        }
    }

    fn reaches(&self, row: usize, from: usize, to: usize) -> (bool, bool) {
        let line = self.cells.get(row).map_or(&[][..], Vec::as_slice);
        let tail = |at: usize| usize::from(line.get(at).is_some_and(|c| c.0 == TAIL));
        (from <= tail(from), to + tail(to) >= line.len())
    }

    pub(super) fn rejoin(&mut self, marks: &str) {
        let mut lists = marks.split(';').map(|list| {
            list.bytes().map(|mark| match mark {
                b'1' => Wrap::Loose,
                b'2' => Wrap::Soft,
                _ => Wrap::Hard,
            })
        });
        let mut set = |wraps: &mut dyn Iterator<Item = &mut Wrap>| {
            for (wrap, mark) in wraps.zip(lists.next().into_iter().flatten()) {
                *wrap = mark;
            }
        };
        set(&mut self.soft.back_mut().into_iter());
        set(&mut self.wraps.iter_mut());
        set(&mut self.primary_wraps.iter_mut());
    }

    fn push_history(&mut self, row: usize) {
        let (lines, bytes) = self.limit;
        if self.primary.is_some() || lines == 0 {
            return;
        }
        write_line(
            &mut self.line,
            self.cells.get(row).map_or(&[], Vec::as_slice),
        );
        let len = self.line.len();
        self.scrolled = self.scrolled.saturating_add(1);
        if len > bytes {
            self.soft.back_mut().into_iter().for_each(harden);
            return;
        }
        while self.lens.len() >= lines || self.history.len() + len > bytes {
            let Some(old) = self.lens.pop_front() else {
                break;
            };
            self.soft.pop_front();
            self.history.drain(..old);
        }
        self.history.extend(self.line.as_bytes());
        self.lens.push_back(len);
        self.soft
            .push_back(self.wraps.get(row).copied().unwrap_or_default());
    }

    pub(super) fn scroll_up(&mut self, n: usize) {
        let steps = n.min(self.bottom - self.top + 1);
        if steps == 0 {
            return;
        }
        if self.top == 0 {
            for row in 0..steps {
                self.push_history(row);
            }
        } else {
            self.part(self.top);
        }
        if let Some(rows) = self.cells.get_mut(self.top..=self.bottom) {
            rows.rotate_left(steps);
            rows.iter_mut().rev().take(steps).for_each(Vec::clear);
        }
        if let Some(wraps) = self.wraps.get_mut(self.top..=self.bottom) {
            wraps.rotate_left(steps);
            wraps.iter_mut().rev().take(steps).for_each(harden);
        }
    }

    pub(super) fn scroll_down(&mut self, n: usize) {
        let steps = n.min(self.bottom - self.top + 1);
        if steps == 0 {
            return;
        }
        if let Some(rows) = self.cells.get_mut(self.top..=self.bottom) {
            rows.rotate_right(steps);
            rows.iter_mut().take(steps).for_each(Vec::clear);
        }
        if let Some(wraps) = self.wraps.get_mut(self.top..=self.bottom) {
            wraps.rotate_right(steps);
            wraps.iter_mut().take(steps).for_each(harden);
        }
        self.part(self.top);
        self.wraps
            .iter_mut()
            .skip(self.bottom)
            .take(1)
            .for_each(harden);
    }

    pub(super) fn linefeed(&mut self) {
        if self.row == self.bottom {
            self.scroll_up(1);
        } else if self.row + 1 < self.rows {
            self.row += 1;
        }
    }

    pub(super) fn reverse_index(&mut self) {
        if self.row == self.top {
            self.scroll_down(1);
        } else {
            self.row = self.row.saturating_sub(1);
        }
    }

    pub(super) fn goto(&mut self, row: usize, col: usize) {
        self.row = row.min(self.rows - 1);
        self.col = col.min(self.cols - 1);
        self.wrap_next = false;
    }

    pub(super) fn margins(&mut self, top: usize, bottom: usize) {
        if top < bottom && bottom < self.rows {
            (self.top, self.bottom) = (top, bottom);
            self.goto(0, 0);
        }
    }

    pub(super) fn erase(&mut self, row: usize, from: usize, to: usize) {
        if self.cells.get(row).is_none_or(|line| from >= line.len()) {
            return;
        }
        let (first, last) = self.reaches(row, from, to);
        if first {
            self.part(row);
        }
        if last {
            self.loosen(row);
        }
        let Some(line) = self.cells.get_mut(row) else {
            return;
        };
        if to >= line.len() {
            line.truncate(from);
        } else if let Some(cells) = line.get_mut(from..to) {
            cells.fill(space());
        }
    }

    pub(super) fn erase_display(&mut self, mode: u16) {
        let (row, col) = (self.row, self.col);
        match mode {
            0 => {
                self.erase(row, col, self.cols);
                for r in row + 1..self.rows {
                    self.erase(r, 0, self.cols);
                }
            }
            1 => {
                for r in 0..row {
                    self.erase(r, 0, self.cols);
                }
                self.erase(row, 0, col + 1);
            }
            2 | 3 => {
                for r in 0..self.rows {
                    self.erase(r, 0, self.cols);
                }
                if mode == 3 {
                    self.history.clear();
                    self.lens.clear();
                    self.soft.clear();
                }
            }
            _ => {}
        }
    }

    pub(super) fn lines_at_cursor(&mut self, n: usize, insert: bool) {
        if self.row < self.top || self.row > self.bottom {
            return;
        }
        let steps = n.min(self.bottom - self.row + 1);
        if steps == 0 {
            return;
        }
        if let Some(rows) = self.cells.get_mut(self.row..=self.bottom) {
            if insert {
                rows.rotate_right(steps);
                rows.iter_mut().take(steps).for_each(Vec::clear);
            } else {
                rows.rotate_left(steps);
                rows.iter_mut().rev().take(steps).for_each(Vec::clear);
            }
        }
        if let Some(wraps) = self.wraps.get_mut(self.row..=self.bottom) {
            if insert {
                wraps.rotate_right(steps);
                wraps.iter_mut().take(steps).for_each(harden);
            } else {
                wraps.rotate_left(steps);
                wraps.iter_mut().rev().take(steps).for_each(harden);
            }
        }
        self.part(self.row);
        self.wraps
            .iter_mut()
            .skip(self.bottom)
            .take(1)
            .for_each(harden);
    }

    pub(super) fn chars_at_cursor(&mut self, n: usize, insert: bool) {
        let (row, col, cols) = (self.row, self.col, self.cols);
        if self.cells.get(row).is_none_or(|line| col >= line.len()) {
            return;
        }
        if self.reaches(row, col, cols).0 {
            self.overwrite(row);
        }
        self.loosen(row);
        let Some(line) = self.cells.get_mut(self.row) else {
            return;
        };
        reach(line, cols);
        let Some(line) = line.get_mut(col..) else {
            return;
        };
        let n = n.min(cols - col);
        if insert {
            line.rotate_right(n);
            line.iter_mut().take(n).for_each(|c| *c = space());
        } else {
            line.rotate_left(n);
            line.iter_mut().rev().take(n).for_each(|c| *c = space());
        }
    }

    pub(super) fn set_alt(&mut self, on: bool) {
        if on && self.primary.is_none() {
            let blank = vec![self.blank(); self.rows];
            let cells = std::mem::replace(&mut self.cells, blank);
            self.primary = Some((cells, (self.row, self.col)));
            self.primary_wraps = std::mem::replace(&mut self.wraps, vec![Wrap::Hard; self.rows]);
        } else if !on && let Some((cells, (row, col))) = self.primary.take() {
            self.cells = cells;
            self.wraps = std::mem::take(&mut self.primary_wraps);
            self.goto(row, col);
        }
    }

    pub(super) fn resize(&mut self, size: Size) {
        let (rows, cols) = (usize::from(size.rows.max(1)), usize::from(size.cols.max(1)));
        let fit = |cells: &mut Cells| {
            for line in cells.iter_mut() {
                line.truncate(cols);
            }
        };
        fit(&mut self.cells);
        if cols > self.cols {
            self.soft.iter_mut().for_each(loose);
            self.wraps.iter_mut().for_each(loose);
            self.primary_wraps.iter_mut().for_each(loose);
        }
        self.cols = cols;
        while self.cells.len() > rows
            && self.cells.len() - 1 > self.row
            && self.cells.last().is_some_and(|l| line_text(l).is_empty())
        {
            self.cells.pop();
            self.wraps.pop();
        }
        while self.cells.len() > rows {
            self.push_history(0);
            self.cells.remove(0);
            self.wraps.remove(0);
            self.row = self.row.saturating_sub(1);
        }
        self.cells.resize(rows, Vec::new());
        self.wraps.resize(rows, Wrap::Hard);
        if let Some((cells, _)) = &mut self.primary {
            fit(cells);
            cells.resize(rows, Vec::new());
            self.primary_wraps.resize(rows, Wrap::Hard);
        }
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        self.goto(self.row, self.col);
    }

    pub(super) fn reply(&mut self, bytes: &[u8]) {
        self.replies.extend_from_slice(bytes);
        self.answered = true;
    }

    pub(super) fn soft_wrap(&mut self) {
        let edge = if self.wrap_next {
            self.col
        } else {
            self.col.saturating_sub(1)
        };
        let line = self.cells.get(self.row);
        let filled = line
            .and_then(|l| l.get(edge))
            .is_some_and(|c| c.0 != glyph(' '));
        if let Some(wrap) = self.wraps.get_mut(self.row) {
            *wrap = if filled { Wrap::Soft } else { Wrap::Hard };
        }
    }

    fn printed_over(&mut self, (c, span): (char, usize), joined: bool) {
        let (row, col) = (self.row, self.col);
        let old = self.cells.get(row).and_then(|line| line.get(col));
        let same = old.is_some_and(|old| old.0 == glyph(c));
        let (first, last) = self.reaches(row, col, col + span);
        if first && !joined {
            self.overwrite(row);
        }
        if last && !same {
            self.loosen(row);
        }
    }

    pub(super) fn put(&mut self, c: char, span: usize, joined: bool) {
        let (col, pen) = (self.col, self.pen);
        if col <= 1 || self.wraps.get(self.row) != Some(&Wrap::Hard) {
            self.printed_over((c, span), joined);
        }
        let Some(line) = self.cells.get_mut(self.row) else {
            return;
        };
        if span == 1 && line.len() == col {
            return line.push((glyph(c), pen));
        }
        if line.get(col).is_some_and(|c| c.0 == TAIL)
            && let Some(head) = line.get_mut(col.saturating_sub(1))
        {
            *head = space();
        }
        if let Some(tail) = line.get_mut(col + span).filter(|c| c.0 == TAIL) {
            *tail = space();
        }
        reach(line, col + span);
        for (i, cell) in line.iter_mut().skip(col).take(span).enumerate() {
            *cell = (if i == 0 { glyph(c) } else { TAIL }, pen);
        }
    }

    pub(super) fn combine(&mut self, c: char) {
        let Some(mut col) = self.col.checked_sub(usize::from(!self.wrap_next)) else {
            return;
        };
        let Some(line) = self.cells.get_mut(self.row) else {
            return;
        };
        if line.get(col).is_some_and(|c| c.0 == TAIL) {
            col = col.saturating_sub(1);
        }
        reach(line, col + 1);
        let cell = line.get_mut(col);
        if let Some(slot) = cell.and_then(|c| c.0.iter_mut().find(|s| **s == '\0')) {
            *slot = c;
        }
    }
}
