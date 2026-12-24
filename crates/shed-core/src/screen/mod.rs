mod grid;
#[cfg(any(test, kani))]
mod laws;
mod paint;
#[cfg(test)]
mod props;
pub mod report;
mod vt;

pub use report::{Child, Report, STATES};
pub(crate) use vt::cells;

use std::borrow::Cow;
use std::fmt::Write as _;

use vte::Parser;

use crate::redact::{Wrap, redact_rows};
use grid::{Grid, TAIL, chars, space};
use paint::{WRAPS, join, line_text, paint, runs, write_sgr, write_wraps};

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// A terminal size in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// Rows (lines), at least 1.
    pub rows: u16,
    /// Columns, at least 1.
    pub cols: u16,
}

/// A colour: a palette index (0–15 the named colours, up to 255 the xterm palette) or 24-bit RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Index(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four SGR attributes are independent flags"
)]
pub struct Pen {
    /// Foreground.
    pub fg: Option<Color>,
    /// Background.
    pub bg: Option<Color>,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underline.
    pub underline: bool,
    /// Foreground and background swapped.
    pub inverse: bool,
}

/// Consecutive cells of one row with the same pen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// The cells' characters.
    pub text: String,
    /// Their pen.
    pub pen: Pen,
}

/// The visible screen as runs, for drawing it elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The size.
    pub size: Size,
    /// The cursor's row and column, from 0.
    pub cursor: (u16, u16),
    /// The lines in scrollback.
    pub scrollback: usize,
    /// One list of runs per row; trailing blank cells in the default pen are dropped.
    pub rows: Vec<Vec<Run>>,
}

/// A VT screen: feed it the program's output and read back plain text.
pub struct Screen {
    parser: Parser,
    grid: Grid,
}

impl Screen {
    /// A blank screen of `size` that keeps at most `scrollback` lines that scrolled off the top.
    #[must_use]
    pub fn new(size: Size, scrollback: usize) -> Self {
        Self::bounded(size, scrollback, usize::MAX)
    }

    #[must_use]
    pub fn bounded(size: Size, lines: usize, bytes: usize) -> Self {
        Self {
            parser: Parser::new(),
            grid: Grid::new(size, (lines, bytes)),
        }
    }

    /// Feeds program output through the VT parser.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.grid, bytes);
    }

    pub(crate) fn rejoin(&mut self, repaint: &str) {
        if let Some((_, marks)) = repaint.rsplit_once(WRAPS) {
            self.grid.rejoin(marks);
        }
    }

    pub fn relay(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.relay_cow(bytes).into_owned()
    }

    /// Feeds bytes through the VT parser and returns them without answered query escapes, borrowing when unchanged.
    pub fn relay_cow<'a>(&mut self, bytes: &'a [u8]) -> Cow<'a, [u8]> {
        let mut cursor = 0usize;
        let mut out: Option<Vec<u8>> = None;
        while cursor < bytes.len() {
            let slice = bytes.get(cursor..).unwrap_or_default();
            self.grid.answered = false;
            let n = self.parser.advance_until_terminated(&mut self.grid, slice);
            let done = slice.get(..n).unwrap_or(slice);
            if self.grid.answered {
                let keep = done.iter().rposition(|&b| b == 0x1b).unwrap_or(done.len());
                let buf = out.get_or_insert_with(|| {
                    let mut v = Vec::with_capacity(bytes.len());
                    v.extend_from_slice(bytes.get(..cursor).unwrap_or_default());
                    v
                });
                buf.extend_from_slice(done.get(..keep).unwrap_or(done));
            } else if let Some(buf) = &mut out {
                buf.extend_from_slice(done);
            }
            cursor += done.len();
        }
        out.map_or(Cow::Borrowed(bytes), Cow::Owned)
    }

    /// Takes the bytes the screen owes the program (answers to cursor and device queries).
    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.grid.replies)
    }

    pub fn take_reports(&mut self) -> Vec<Report> {
        std::mem::take(&mut self.grid.reports)
    }

    /// The visible screen as plain text: one line per row, trailing spaces and blank rows dropped.
    #[must_use]
    pub fn text(&self) -> String {
        join(self.grid.visible())
    }

    /// The last `n` lines of scrollback followed by the visible screen, as plain text.
    #[must_use]
    pub fn history(&self, n: usize) -> String {
        let (from, to) = self.history_span(n);
        self.rows(from, to).join("\n")
    }

    /// The rows `history(n)` reads, numbered so the visible screen's first row is `scrolled()`.
    #[must_use]
    pub fn history_span(&self, n: usize) -> (u64, u64) {
        let (g, first) = (&self.grid, self.first_kept());
        let end = match g.cells.iter().rposition(|r| !line_text(r).is_empty()) {
            Some(last) => g.scrolled.saturating_add(count(last + 1)),
            None => first.saturating_add(
                g.lens
                    .iter()
                    .rposition(|&l| l > 0)
                    .map_or(0, |i| count(i + 1)),
            ),
        };
        (end.saturating_sub(count(n)).max(first), end)
    }

    /// Rows `from..to`, numbered as in `history_span`, redacted with the kept rows that soft-wrap into the first.
    #[must_use]
    pub fn redacted(&self, from: u64, to: u64) -> String {
        let (g, first) = (&self.grid, self.first_kept());
        let wraps = |at: u64| {
            let wrap = match at.checked_sub(g.scrolled) {
                Some(row) => usize::try_from(row).ok().and_then(|r| g.wraps.get(r)),
                None if g.primary.is_some() && at.saturating_add(1) == g.scrolled => None,
                None => usize::try_from(at.saturating_sub(first))
                    .ok()
                    .and_then(|i| g.soft.get(i)),
            };
            wrap.copied().unwrap_or_default()
        };
        let from = from.max(first);
        if from >= to {
            return String::new();
        }
        let mut start = from;
        while start > first && wraps(start - 1) != Wrap::Hard {
            start -= 1;
        }
        let text = self.rows(start, to).join("\n");
        let at = |i: usize| start.saturating_add(count(i));
        let skip = usize::try_from(from - start).unwrap_or(usize::MAX);
        let shown = redact_rows(&text, skip, |i, _, _| wraps(at(i)));
        let lines: Vec<&str> = shown.split('\n').skip(skip).collect();
        lines.join("\n")
    }

    /// `text()` redacted with the kept rows that soft-wrap into its first row.
    #[must_use]
    pub fn redacted_text(&self) -> String {
        let (from, to) = self.text_span();
        self.redacted(from, to)
    }

    /// The rows `text()` reads, numbered as in `history_span`.
    #[must_use]
    pub fn text_span(&self) -> (u64, u64) {
        let g = &self.grid;
        let rows = g.cells.iter().rposition(|r| !line_text(r).is_empty());
        let to = g.scrolled.saturating_add(rows.map_or(0, |r| count(r + 1)));
        (g.scrolled, to)
    }

    fn first_kept(&self) -> u64 {
        self.grid
            .scrolled
            .saturating_sub(count(self.grid.lens.len()))
    }

    fn rows(&self, from: u64, to: u64) -> Vec<String> {
        let (g, first) = (&self.grid, self.first_kept());
        let kept = |at: u64| usize::try_from(at.saturating_sub(first)).unwrap_or(usize::MAX);
        let shown = |at: u64| usize::try_from(at.saturating_sub(g.scrolled)).unwrap_or(usize::MAX);
        let mut rows = g.scrollback_range(kept(from), kept(to.min(g.scrolled)));
        let visible = g.cells.iter().take(shown(to)).skip(shown(from));
        rows.extend(visible.map(|r| line_text(r)));
        rows
    }

    /// How many lines have scrolled off the top so far, kept or not.
    #[must_use]
    pub fn scrolled(&self) -> u64 {
        self.grid.scrolled
    }

    /// The kept lines that scrolled off after the first `seq`, and how many after it are no longer kept.
    #[must_use]
    pub fn scrolled_since(&self, seq: u64) -> (Vec<String>, u64) {
        let new = self.grid.scrolled.saturating_sub(seq);
        if new == 0 {
            return (Vec::new(), 0);
        }
        let kept = self.grid.lens.len();
        let fresh = usize::try_from(new).unwrap_or(usize::MAX).min(kept);
        let lost = new.saturating_sub(u64::try_from(kept).unwrap_or(u64::MAX));
        (self.grid.scrollback_tail(fresh), lost)
    }

    /// The visible screen as runs, with the cursor and the scrollback length.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let g = &self.grid;
        let clamp = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        let rows = g.cells.iter().map(|row| runs(row)).collect();
        Snapshot {
            size: g.size(),
            cursor: (clamp(g.row), clamp(g.col)),
            scrollback: g.lens.len(),
            rows,
        }
    }

    /// The current size.
    #[must_use]
    pub fn size(&self) -> Size {
        self.grid.size()
    }

    /// Whether the program has turned bracketed paste on (`ESC [ ? 2004 h`).
    #[must_use]
    pub fn bracketed_paste(&self) -> bool {
        self.grid.paste
    }

    /// Changes the size. Rows that no longer fit move into scrollback; lines are not re-wrapped.
    pub fn resize(&mut self, size: Size) {
        self.grid.resize(size);
    }

    /// VT text that gives a blank screen of this size the same rows, pens, cursor and modes.
    #[must_use]
    pub fn repaint(&self) -> String {
        let g = &self.grid;
        let mut out = String::from("\x1b[?1049l\x1b[r\x1b[H\x1b[2J");
        if let Some((cells, (row, col))) = &g.primary {
            paint(&mut out, cells);
            write!(out, "\x1b[{};{}H\x1b[?1049h", row + 1, col + 1).ok();
        }
        paint(&mut out, &g.cells);
        if g.top > 0 || g.bottom + 1 < g.rows {
            write!(out, "\x1b[{};{}r", g.top + 1, g.bottom + 1).ok();
        }
        let (saved, row) = (g.saved, g.cells.get(g.row));
        write!(out, "\x1b[{};{}H\x1b7", saved.0 + 1, saved.1 + 1).ok();
        let tail = row.and_then(|l| l.get(g.col)).is_some_and(|c| c.0 == TAIL);
        let col = g.col - usize::from(g.wrap_next && tail);
        write!(out, "\x1b[{};{}H", g.row + 1, col + 1).ok();
        if g.wrap_next {
            let (glyph, pen) = row.and_then(|l| l.get(col)).copied().unwrap_or_else(space);
            write_sgr(&mut out, &pen);
            out.extend(chars(&glyph));
        }
        write_sgr(&mut out, &g.pen);
        out.push_str(if g.paste {
            "\x1b[?2004h"
        } else {
            "\x1b[?2004l"
        });
        let above: Vec<Wrap> = g.soft.back().copied().into_iter().collect();
        write_wraps(&mut out, [&above, &g.wraps, &g.primary_wraps]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(rows: u16, cols: u16, scrollback: usize, input: &str) -> Screen {
        let mut s = Screen::new(Size { rows, cols }, scrollback);
        s.feed(input.as_bytes());
        s
    }

    fn repainted(onto: &mut Screen, from: &Screen) {
        let repaint = from.repaint();
        onto.feed(repaint.as_bytes());
        onto.rejoin(&repaint);
    }

    #[test]
    fn a_repaint_fed_to_a_blank_screen_gives_the_same_screen() {
        let mut s = screen(4, 6, 10, "\x1b[1;31mred\x1b[0m 世e\u{301}\r\n");
        s.feed("\x1b[48;2;1;2;3mbg\x1b[0m\x1b[2;4H\x1b7\x1b[?2004h\x1b[?1049h".as_bytes());
        s.feed("alt\x1b[38;5;200;4m\x1b[2;3r\x1b[4;1Habcdef".as_bytes());
        let mut t = screen(4, 6, 10, "");
        repainted(&mut t, &s);
        assert_eq!((t.snapshot(), t.repaint()), (s.snapshot(), s.repaint()));
        for more in ["x\x1b8y", "\x1b[?1049l", "z\r\n\r\n\r\n"] {
            s.feed(more.as_bytes());
            t.feed(more.as_bytes());
            assert_eq!(t.snapshot(), s.snapshot(), "after {more:?}");
        }
        assert!(t.bracketed_paste());
    }

    #[test]
    fn prints_lines_and_drops_trailing_blanks() {
        assert_eq!(screen(5, 20, 10, "hello\r\nworld  ").text(), "hello\nworld");
    }

    #[test]
    fn wraps_at_the_last_column() {
        assert_eq!(screen(3, 4, 10, "abcdef").text(), "abcd\nef");
    }

    #[test]
    fn cursor_moves_and_erases() {
        let s = screen(3, 10, 10, "xxxxx\x1b[1;3HAB\x1b[K\r\n\x1b[2Cz");
        assert_eq!(s.text(), "xxAB\n  z");
        assert_eq!(screen(3, 10, 10, "abc\r\ndef\x1b[2J").text(), "");
    }

    #[test]
    fn scrollback_is_bounded() {
        let s = screen(2, 10, 3, "1\r\n2\r\n3\r\n4\r\n5\r\n6");
        assert_eq!(s.text(), "5\n6");
        assert_eq!(s.history(100), "2\n3\n4\n5\n6");
        assert_eq!(s.history(2), "5\n6");
    }

    #[test]
    fn scrolled_since_counts_the_lines_trimmed_unread() {
        let mut s = screen(2, 10, 3, "1\r\n2\r\n");
        assert_eq!(
            (s.scrolled(), s.scrolled_since(0)),
            (1, (vec!["1".into()], 0))
        );
        s.feed(b"3\r\n4\r\n5\r\n6\r\n");
        assert_eq!(
            s.scrolled_since(1),
            (vec!["3".into(), "4".into(), "5".into()], 1)
        );
        assert_eq!(s.scrolled_since(s.scrolled()), (Vec::new(), 0));
    }

    #[test]
    fn scrollback_bytes_are_bounded_by_whole_lines() {
        let mut s = Screen::bounded(Size { rows: 1, cols: 10 }, 100, 7);
        s.feed("é1\r\né2\r\né3\r\né4".as_bytes());
        assert_eq!(s.history(100), "é2\né3\né4");
        assert_eq!(s.grid.history.len(), 6);
        s.feed(b"\x1b[3J");
        assert_eq!((s.grid.history.len(), s.grid.lens.len()), (0, 0));
    }

    #[test]
    fn alternate_screen_keeps_the_primary_and_no_history() {
        let mut s = screen(2, 10, 10, "main");
        s.feed(b"\x1b[?1049h\x1b[Halt\r\n1\r\n2\r\n3");
        assert_eq!(s.text(), "2\n3");
        s.feed(b"\x1b[?1049l");
        assert_eq!(s.text(), "main");
        assert_eq!(s.history(10), "main");
    }

    #[test]
    fn resize_moves_rows_into_scrollback() {
        let mut s = screen(4, 10, 10, "a\r\nb\r\nc\r\nd");
        s.resize(Size { rows: 2, cols: 1 });
        assert_eq!(s.text(), "c\nd");
        assert_eq!(s.history(10), "a\nb\nc\nd");
        assert_eq!(s.size(), Size { rows: 2, cols: 1 });
    }

    #[test]
    fn osc_7501_reports_state_and_never_reaches_the_screen() {
        let mut s = screen(3, 20, 0, "a\x1b]7501;state=working\x07b");
        assert_eq!(s.text(), "ab");
        let working = Report {
            state: "working".into(),
            ..Report::default()
        };
        assert_eq!(s.take_reports(), vec![working]);
        assert_eq!(s.take_reports(), vec![]);
        s.feed(b"\x1b]7501;state=blocked;note=needs a; reply\x1b\\c");
        s.feed(b"\x1b]7501;state=bogus\x07\x1b]2;title\x07");
        assert_eq!(s.text(), "abc");
        let blocked = Report {
            state: "blocked".into(),
            note: Some("needs a; reply".into()),
            ..Report::default()
        };
        assert_eq!(s.take_reports(), vec![blocked]);
    }

    fn program_status(osc: &str) -> Vec<Report> {
        let mut s = screen(3, 20, 0, &format!("\x1b]7501;{osc}\x1b\\"));
        assert_eq!(s.text(), "");
        s.take_reports()
    }

    #[test]
    fn osc_7501_reads_every_state_and_key() {
        for state in ["idle", "working", "done", "blocked", "error", "clear"] {
            let got = program_status(&format!("state={state}"));
            assert_eq!(got.first().map(|r| r.state.as_str()), Some(state));
        }
        let full = "state=blocked: kind=question :progress=40:app=make:id=build/tests:title=RG9jcw==:msg=T3ZlcndyaXRlIGNvbmZpZy50b21sPw==:x=1:bad";
        let blocked = Report {
            state: "blocked".into(),
            id: Some("build/tests".into()),
            kind: Some("question".into()),
            progress: Some(40),
            app: Some("make".into()),
            title: Some("Docs".into()),
            msg: Some("Overwrite config.toml?".into()),
            ..Report::default()
        };
        assert_eq!(program_status(full), vec![blocked]);
        let loose =
            program_status("state=done:kind=auth:progress=50:app=a b:state=working:progress=101");
        let working = Report {
            state: "working".into(),
            ..Report::default()
        };
        assert_eq!(loose, vec![working]);
    }

    #[test]
    fn osc_7501_drops_garbled_reports() {
        for osc in [
            "state=bogus",
            "kind=auth",
            "state=done:id=a//b",
            "state=done:id=a/b/c/d/e/f/g/h/i",
            "state=done:msg=QUFBQ",
            "state=done:msg=QQ=Q",
            "state=done:msg=Cg==",
            "state=done:title=/w==",
            &format!("state=done:title={}", "QUFB".repeat(65)),
        ] {
            assert_eq!(program_status(osc), vec![], "{osc}");
        }
    }

    #[test]
    fn osc_7501_probe_gets_the_spec_reply_in_the_same_terminator() {
        let reply = b"\x1b]7501;?:states=idle,working,done,blocked,error,clear:kinds=permission,question,auth";
        let mut s = screen(3, 20, 0, "\x1b]7501;?\x07");
        assert_eq!(s.take_replies(), [&reply[..], b"\x07"].concat());
        s.feed(b"\x1b]7501;?\x1b\\");
        assert_eq!(s.take_replies(), [&reply[..], b"\x1b\\"].concat());
        assert_eq!((s.take_reports(), s.text()), (vec![], String::new()));
    }

    #[test]
    fn jan_osc_9999_maps_waiting_to_blocked_and_ignores_garbage() {
        let mut s = screen(
            3,
            20,
            0,
            "\x1b]9999;{\"agentType\":\"jan\",\"state\":\"waiting\"}\x07",
        );
        let report: Vec<_> = s
            .take_reports()
            .into_iter()
            .map(|r| (r.state, r.source))
            .collect();
        assert_eq!(report, vec![("blocked".into(), Some("jan-osc9999".into()))]);
        s.feed(b"\x1b]9999;{\"state\":\x07\x1b]9999;[1]\x07\x1b]9999;{\"state\":7}\x07x");
        assert_eq!((s.take_reports(), s.text()), (vec![], "x".into()));
    }

    #[test]
    fn sgr_sets_the_pen_and_snapshot_groups_cells_into_runs() {
        let s = screen(
            3,
            20,
            5,
            "a\x1b[1;31mb\x1b[38;5;200;48:2::1:2:3;7mc\x1b[22;27;39;49;3;4md\x1b[mE \r\n\r\nz\x1b[1;2H",
        );
        let red_bold = Pen {
            fg: Some(Color::Index(1)),
            bold: true,
            ..Pen::default()
        };
        let mixed = Pen {
            fg: Some(Color::Index(200)),
            bg: Some(Color::Rgb(1, 2, 3)),
            inverse: true,
            ..red_bold
        };
        let plain = |text: &str| Run {
            text: text.into(),
            pen: Pen::default(),
        };
        let snap = s.snapshot();
        let first = vec![
            plain("a"),
            Run {
                text: "b".into(),
                pen: red_bold,
            },
            Run {
                text: "c".into(),
                pen: mixed,
            },
            Run {
                text: "d".into(),
                pen: Pen {
                    italic: true,
                    underline: true,
                    ..Pen::default()
                },
            },
            plain("E"),
        ];
        assert_eq!(snap.rows, vec![first, vec![], vec![plain("z")]]);
        assert_eq!((snap.cursor, snap.scrollback), ((0, 1), 0));
        assert_eq!(snap.size, Size { rows: 3, cols: 20 });
        assert_eq!(s.text(), "abcdE\n\nz");
    }

    #[test]
    fn wide_and_combining_characters_keep_the_box_edge_in_its_column() {
        let s = screen(
            4,
            10,
            0,
            "┌──────┐\r\n│日本語\x1b[2;8H│\r\n│😀e\u{301}x\x1b[3;8H│\r\n└──────┘",
        );
        assert_eq!(s.text(), "┌──────┐\n│日本語│\n│😀e\u{301}x  │\n└──────┘");
    }

    #[test]
    fn a_wide_character_at_the_last_column_wraps_whole() {
        assert_eq!(screen(3, 5, 0, "abcd日x").text(), "abcd\n日x");
        assert_eq!(screen(3, 5, 0, "abcde\u{301}日").text(), "abcde\u{301}\n日");
    }

    #[test]
    fn rows_past_their_written_cells_read_as_blanks() {
        let mut s = screen(
            3,
            10,
            5,
            "ab\x1b[1;6Hx\x1b[1;3H\x1b[2@\x1b[2;4H\u{301}\x1b[3;9Hyz",
        );
        s.feed(b"\x1b[3;2H\x1b[3P\x1b[1;9H\x1b[X");
        assert_eq!(s.text(), "ab     x\n   \u{301}\n     yz");
        s.resize(Size { rows: 2, cols: 12 });
        s.feed(b"\x1b[2;12Hq\x1b[1;1H\x1b[K");
        assert_eq!(s.text(), "\n     yz    q");
        assert_eq!(s.history(5), "ab     x\n\n     yz    q");
    }

    #[test]
    fn bug_838_a_tail_of_a_wrapped_link_is_redacted_with_the_rows_above_it() {
        let mut s = screen(5, 20, 100, "https://x/?token=abcdefghijk&x=1");
        let tail = |s: &Screen, n: usize| {
            let (from, to) = s.history_span(n);
            s.redacted(from, to)
        };
        assert_eq!(s.history(1), "defghijk&x=1");
        assert_eq!(tail(&s, 1), "&x=1");
        assert_eq!(tail(&s, 2), "https://x/?token=[redacted]\n&x=1");
        assert_eq!(tail(&s, 0), "");
        s.resize(Size { rows: 1, cols: 40 });
        assert_eq!(
            (s.text(), s.redacted_text()),
            ("defghijk&x=1".into(), "&x=1".into())
        );
        assert_eq!(tail(&s, 1), "&x=1");
        let mut long = screen(
            5,
            20,
            1000,
            &format!("https://x/?token={}&x=1", "a1".repeat(3000)),
        );
        for n in [1, 2, 300] {
            let shown = tail(&long, n);
            assert_eq!(shown.split('\n').count(), n, "{n}");
            assert!(
                !shown.contains("a1") && !shown.contains("1&"),
                "{n}: {shown}"
            );
        }
        long.feed(b"\x1b[?1049h");
        assert_eq!(long.redacted_text(), "");
    }

    #[test]
    fn bug_838_a_repaint_keeps_the_soft_wraps_a_redacted_read_needs() {
        for input in [
            "https://example.com?token=abc&state=ok",
            "\x1b[?1049hhttps://x/?token=abcdefghijk0123456789xy",
            "https://x/?token=abc&x=\x1b[?1049h\x1b[?1049l",
            "https://x/?token=abc&x=1234567世ok",
        ] {
            let s = screen(4, 20, 100, input);
            let mut t = screen(4, 20, 100, "");
            repainted(&mut t, &s);
            assert_eq!(t.snapshot(), s.snapshot(), "{input:?}");
            assert_eq!(t.redacted_text(), s.redacted_text(), "{input:?}");
            assert!(!t.redacted_text().contains("abc"), "{input:?}");
        }
        let mut s = screen(4, 20, 100, "https://x/?token=abcdefghijk&x=1");
        let wide = Size { rows: 4, cols: 40 };
        s.resize(wide);
        let mut t = Screen::new(wide, 100);
        repainted(&mut t, &s);
        assert_eq!(t.snapshot(), s.snapshot());
        assert_eq!(t.redacted_text(), "https://x/?token=[redacted]\n&x=1");
        assert_eq!(t.repaint(), s.repaint());
        let s = screen(4, 20, 100, "https://x/?token=abc\r\ndefghijklmnopqrstuvw");
        let mut t = screen(4, 20, 100, "");
        repainted(&mut t, &s);
        assert_eq!(
            t.redacted_text(),
            "https://x/?token=[redacted]\ndefghijklmnopqrstuvw"
        );
    }

    const LINK: &str = "https://x.co/auth?client_id=abc&scope=a%20b&state=";

    fn token() -> String {
        format!("sk-ant-{}", "oat01-a1b2c3d4e5f6g7h8i9j0k1l2m3n4")
    }

    fn straddling(up: usize) -> Screen {
        let link = format!("{LINK}{}", "xyz%20".repeat(60));
        let feed = format!("{}{link}{}", "\r\n".repeat(20), "\r\n".repeat(up));
        screen(24, 80, 1000, &feed)
    }

    #[test]
    fn bug_838_a_token_printed_over_a_link_that_left_the_screen_stays_redacted() {
        let token = token();
        for change in [
            "\x1b[H\x1b[2J",
            "\x1b[H\x1b[J",
            "\x1b[H\x1b[K",
            "\x1b[H\x1b[2J\x1b[3J",
            "\x1b[H\x1b[2K",
            "\x1b[H\x1b[80X",
            "\x1b[H\x1b[80P",
            "\x1b[H\x1b[M\x1b[K",
            "\x1b[H\x1b[L",
            "\x1b[H\x1bM",
            "\x1b[H\x1b[T",
            "\x1b[H",
            "\x1b[1;4H",
        ] {
            for up in 0..24 {
                let mut s = straddling(up);
                s.feed(format!("{change}{token}").as_bytes());
                assert!(s.text().contains(&token), "{change:?} {up}");
                let shown = s.redacted_text();
                assert!(!shown.contains(&token), "{change:?} {up}: {shown}");
                assert!(shown.contains("[redacted]"), "{change:?} {up}: {shown}");
                let (from, to) = s.history_span(usize::MAX);
                let all = s.redacted(from, to);
                let placed = change == "\x1b[1;4H";
                assert!(placed || !all.contains(&token), "{change:?} {up}: {all}");
            }
        }
    }

    #[test]
    fn bug_838_a_row_redrawn_over_a_wrapped_one_does_not_run_on() {
        let token = token();
        let pad = format!("{:30}", "https://x/?s=1");
        for (wrapped, redraw) in [
            ("a".repeat(35), format!("\x1b[H{pad}\r\n{token}")),
            (
                format!("{:15}{pad}ab", ""),
                format!("\x1b[H\x1b[15P\r\n{token}"),
            ),
            (format!("{}{token}", "a".repeat(30)), format!("\x1b[H{pad}")),
            (
                format!("{}{token}", "a".repeat(30)),
                "\x1b[Hhttps://x/?s=1\x1b[K".into(),
            ),
            (
                format!("{}{token}", "a".repeat(30)),
                "\x1b[Hhttps://x/?s=1 \x1b[20@".into(),
            ),
            (
                format!("https://x/?s=1{}{token}", "a".repeat(46)),
                "\x1b[2;1H\x1b[M".into(),
            ),
        ] {
            let s = screen(6, 30, 100, &format!("{wrapped}{redraw}"));
            let shown = s.redacted_text();
            assert!(s.text().contains(&token[..30]), "{redraw:?}: {}", s.text());
            assert!(!shown.contains(&token[..20]), "{redraw:?}: {shown}");
        }
    }

    #[test]
    fn bug_838_a_link_tail_left_on_screen_stays_hidden_through_other_changes_and_a_restore() {
        let link = "https://x/?token=abcdefghijk&x=1";
        for change in [
            "",
            "\x1b[3;1H\x1b[J",
            "\x1b[1;13H\x1b[K",
            "\x1b[1;15Hok",
            "\x1b[2;1Hstatus\x1b[2;1H\x1b[2K",
            "\x1b[?1049h\x1b[H\x1b[2Jalt\x1b[?1049l",
            "\x1b[2;4r\x1b[2;1H\x1b[M\x1b[r",
        ] {
            let mut s = screen(4, 20, 100, &format!("{link}\r\n\n\n"));
            assert_eq!(s.text(), "defghijk&x=1");
            s.feed(change.as_bytes());
            let mut t = screen(4, 20, 100, &format!("{link}\r\n\n\n"));
            repainted(&mut t, &s);
            assert!(s.text().starts_with("defghijk"), "{change:?}");
            for (name, s) in [("live", &s), ("restored", &t)] {
                assert!(s.redacted_text().starts_with("&x=1"), "{name} {change:?}");
            }
            assert_eq!(t.repaint(), s.repaint(), "{change:?}");
        }
        for change in [
            "\x1b[1;20HX",
            "\x1b[1;19H\x1b[P",
            "\x1b[1;18H\x1b[K",
            "\x1b[2;1HX",
        ] {
            let s = screen(4, 20, 100, &format!("{link}{change}"));
            assert!(!s.redacted_text().contains("efgh"), "{change:?}");
        }
        let mut s = screen(4, 20, 100, link);
        s.feed(format!("\x1b[H{}", &link[..20]).as_bytes());
        assert_eq!(s.redacted_text(), "https://x/?token=[redacted]\n&x=1");
    }

    #[test]
    fn bug_838_a_link_cut_off_above_does_not_excuse_a_token_in_its_tail() {
        let token = token();
        let s = screen(4, 30, 100, &format!("https://x/?state={token}&x=1"));
        assert_eq!(s.redacted_text(), s.text());
        assert_eq!(s.redacted(1, 2), "[redacted]&x");
    }

    #[test]
    fn bug_838_a_token_left_beside_a_link_stays_redacted_once_the_screen_widens() {
        let token = token();
        let mut s = screen(
            4,
            24,
            100,
            &format!("\x1b[2;1H{token}\x1b[Hhttps://x/?s=ab%2ab%2ab%2"),
        );
        s.resize(Size { rows: 4, cols: 40 });
        assert_eq!(
            s.redacted_text(),
            "https://x/?s=ab%2ab%2ab%\n[redacted]\n6g7h8i9j0k1l2m3n4"
        );
    }

    #[test]
    fn bug_838_no_mix_of_redraws_shows_a_token_that_redacting_the_text_alone_hides() {
        let token = token();
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut pick = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % n).unwrap()
        };
        let edits = [
            "\r\n",
            "\r\n\n",
            "\x1b[H",
            "\x1b[2;5H",
            "\x1b[J",
            "\x1b[1J",
            "\x1b[2J",
            "\x1b[3J",
            "\x1b[K",
            "\x1b[1K",
            "\x1b[15P",
            "\x1b[9@",
            "\x1b[7X",
            "\x1b[L",
            "\x1b[M",
            "\x1b[S",
            "\x1b[T",
            "\x1bM",
            "\x1b[?1049h",
            "\x1b[?1049l",
            "\x1b[2;3r",
            "\x1b[r",
            "世世世",
        ];
        let widths = [20, 24, 30, 40];
        for _ in 0..500 {
            let mut size = Size {
                rows: 3,
                cols: widths[pick(4)],
            };
            let (mut s, mut log) = (Screen::new(size, 3), String::new());
            for _ in 0..8 {
                let feed = match pick(8) {
                    0 | 1 => format!("https://x/?s={}", "ab%2".repeat(pick(20))),
                    2 => format!("\r{token}"),
                    3 => format!("\r\n{token}"),
                    4 => format!("{:1$}", "https://x/?s=1", usize::from(size.cols)),
                    _ => edits[pick(23)].to_owned(),
                };
                s.feed(feed.as_bytes());
                if pick(9) == 0 {
                    size.cols = widths[pick(4)];
                    s.resize(size);
                }
                write!(log, "{feed:?} {} ", size.cols).unwrap();
                let (from, to) = s.history_span(10);
                for (shown, plain) in [
                    (s.redacted_text(), s.text()),
                    (s.redacted(from, to), s.history(10)),
                ] {
                    let base = crate::redact(&plain, Some(size.cols));
                    let leaks = |at: usize| {
                        let part = &token[at..at + 20];
                        shown.contains(part) && !base.contains(part)
                    };
                    assert!(
                        !(0..=token.len() - 20).any(leaks),
                        "{log}\n{shown}\n--\n{base}"
                    );
                }
            }
        }
    }

    #[test]
    fn bug_838_a_program_cannot_mark_its_own_rows_as_wrapped() {
        let row = format!("{:20}", "https://x/?s=1");
        let input = format!("{row}\r\nabcdef0123456789abcd");
        for mark in ["\x1b]shed-wraps;2;2222;\x07", "\x1b[H\x1b]7501;wrap\x07"] {
            let mut s = screen(4, 20, 100, &format!("{input}{mark}"));
            assert_eq!(s.redacted_text(), "https://x/?s=1\n[redacted]", "{mark:?}");
            assert_eq!(
                (s.take_reports(), s.text()),
                (vec![], input.replace("      \r", ""))
            );
        }
    }

    #[test]
    fn bug_838_a_hard_line_break_ends_a_link_however_full_its_row() {
        let s = screen(3, 20, 100, "https://x/?state=abc\r\nabcdef0123456789abcd");
        assert_eq!(s.redacted(1, 2), "[redacted]");
        assert_eq!(s.redacted_text(), "https://x/?state=abc\n[redacted]");
        let s = screen(3, 20, 100, "https://x/?state=ab abcdef0123456789abcd");
        assert_eq!(s.redacted(1, 2), "[redacted]");
    }

    #[test]
    fn answers_cursor_position_queries() {
        let mut s = screen(5, 10, 0, "ab\x1b[6n");
        assert_eq!(s.take_replies(), b"\x1b[1;3R");
        assert!(s.take_replies().is_empty());
    }
}
