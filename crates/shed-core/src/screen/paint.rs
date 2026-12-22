use std::fmt::Write as _;

use super::grid::{Cell, Cells, chars, glyph, space};
use super::{Color, Pen, Run};
use crate::redact::Wrap;

pub(super) fn write_sgr(out: &mut String, pen: &Pen) {
    out.push_str("\x1b[0");
    if pen.bold {
        out.push_str(";1");
    }
    if pen.italic {
        out.push_str(";3");
    }
    if pen.underline {
        out.push_str(";4");
    }
    if pen.inverse {
        out.push_str(";7");
    }
    for (color, base) in [(pen.fg, 38u8), (pen.bg, 48u8)] {
        match color {
            None => {}
            Some(Color::Index(i)) => {
                write!(out, ";{base};5;{i}").ok();
            }
            Some(Color::Rgb(r, g, b)) => {
                write!(out, ";{base};2;{r};{g};{b}").ok();
            }
        }
    }
    out.push('m');
}

pub(super) const WRAPS: &str = "\x1b]shed-wraps;";

pub(super) fn write_wraps(out: &mut String, lists: [&[Wrap]; 3]) {
    out.push_str(WRAPS);
    for wraps in lists {
        out.extend(wraps.iter().map(|wrap| match wrap {
            Wrap::Hard => '0',
            Wrap::Loose => '1',
            Wrap::Soft => '2',
        }));
        out.push(';');
    }
    out.push('\x07');
}

pub(super) fn paint(out: &mut String, cells: &Cells) {
    let mut pen = None;
    for (r, row) in cells.iter().enumerate() {
        let end = row.iter().rposition(|c| *c != space()).map_or(0, |i| i + 1);
        if end > 0 {
            write!(out, "\x1b[{};1H", r + 1).ok();
        }
        for (glyph, p) in row.iter().take(end) {
            if pen != Some(*p) {
                write_sgr(out, p);
                pen = Some(*p);
            }
            out.extend(chars(glyph));
        }
    }
}

pub(super) fn trim_blank_tail(lines: &mut Vec<String>) {
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
}

pub(super) fn join(mut lines: Vec<String>) -> String {
    trim_blank_tail(&mut lines);
    lines.join("\n")
}
pub(super) fn line_text(row: &[Cell]) -> String {
    let mut s = String::new();
    write_line(&mut s, row);
    s
}

pub(super) fn write_line(s: &mut String, row: &[Cell]) {
    let end = row
        .iter()
        .rposition(|c| c.0 != glyph(' '))
        .map_or(0, |i| i + 1);
    s.clear();
    s.reserve(end);
    for (glyph, _) in row.iter().take(end) {
        match glyph {
            [c, '\0', ..] if *c != '\0' => s.push(*c),
            _ => s.extend(chars(glyph)),
        }
    }
    s.truncate(s.trim_end().len());
}

pub(super) fn runs(row: &[Cell]) -> Vec<Run> {
    let end = row.iter().rposition(|c| *c != space()).map_or(0, |i| i + 1);
    let mut runs: Vec<Run> = Vec::new();
    for (glyph, pen) in row.iter().take(end) {
        match runs.last_mut() {
            Some(run) if run.pen == *pen => run.text.extend(chars(glyph)),
            _ => runs.push(Run {
                text: chars(glyph).collect(),
                pen: *pen,
            }),
        }
    }
    runs
}
