use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use unicode_width::UnicodeWidthChar as _;

use super::grid::{Grid, TAIL};
use super::{Screen, Size};

#[derive(Debug, Clone)]
enum Op {
    Feed(Vec<u8>),
    Resize(u16, u16),
}

fn sequence() -> impl Strategy<Value = Vec<u8>> {
    let ends = b"ABCDEFGHJKLMPSTXabcdefhlmnrsu`@".as_slice();
    let csi = (select(&["", "?"][..]), vec(0_u16..70, 0..4), select(ends));
    let modes = select(&["?47", "?1047", "?1049", "?2004"][..]);
    prop_oneof![
        8 => csi.prop_map(|(mark, args, end)| {
            let args: Vec<String> = args.iter().map(u16::to_string).collect();
            format!("\x1b[{mark}{}{}", args.join(";"), char::from(end)).into_bytes()
        }),
        2 => (modes, any::<bool>())
            .prop_map(|(mode, on)| format!("\x1b[{mode}{}", if on { 'h' } else { 'l' }).into_bytes()),
        3 => select(b"78DEMc".as_slice()).prop_map(|b| vec![0x1b, b]),
        4 => select(b"\n\r\t\x08\x0b".as_slice()).prop_map(|b| vec![b]),
        6 => "[a-z ]{1,9}".prop_map(String::into_bytes),
        3 => select(&["世", "e\u{301}", "😀", "\u{200d}", "\u{301}"][..])
            .prop_map(|s| s.as_bytes().to_vec()),
        2 => vec(any::<u8>(), 0..12),
        1 => vec(any::<u8>(), 0..12).prop_map(|b| [b"\x1b]7501;", &b[..], b"\x07"].concat()),
    ]
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let feed = vec(sequence(), 1..8).prop_map(|parts| Op::Feed(parts.concat()));
    let resize = (0_u16..9, 0_u16..12).prop_map(|(rows, cols)| Op::Resize(rows, cols));
    vec(prop_oneof![5 => feed, 1 => resize], 0..12)
}

fn screen() -> impl Strategy<Value = Screen> {
    (0_u16..7, 0_u16..12, 0_usize..6, 0_usize..40)
        .prop_map(|(rows, cols, lines, bytes)| Screen::bounded(Size { rows, cols }, lines, bytes))
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} {:?}", self.size(), self.grid.limit)
    }
}

fn apply(screen: &mut Screen, op: &Op) {
    match op {
        Op::Feed(bytes) => screen.feed(bytes),
        &Op::Resize(rows, cols) => screen.resize(Size { rows, cols }),
    }
}

fn cut_short(head: &[u8]) -> bool {
    let last = head.utf8_chunks().last();
    last.is_some_and(|chunk| {
        std::str::from_utf8(chunk.invalid()).is_err_and(|e| e.error_len().is_none())
    })
}

fn next_line(op: &Op) -> bool {
    matches!(op, Op::Feed(bytes) if bytes.windows(2).any(|w| w == b"\x1bE"))
}

fn severed(grid: &Grid) -> bool {
    let primary = grid.primary.iter().flat_map(|(cells, _)| cells);
    let mut rows = grid.cells.iter().chain(primary);
    let wide = |c: char| c.width() == Some(2);
    rows.any(|row| {
        let after = row.iter().skip(1).map(Some).chain([None]);
        row.first().is_some_and(|c| c.0 == TAIL)
            || (row.iter().zip(after))
                .any(|(c, next)| wide(c.0[0]) != next.is_some_and(|n| n.0 == TAIL))
    })
}

proptest! {
    #[test]
    fn prop_any_output_and_resize_keep_the_grid_whole(mut screen in screen(), ops in ops()) {
        let mut pending = false;
        for op in &ops {
            apply(&mut screen, op);
            let grid = &screen.grid;
            // TODO(#863): `ESC E` leaves a pending wrap
            pending |= next_line(op);
            prop_assert!(pending || grid.wrap_holds(), "wrap after {:?}", op);
            prop_assert!(grid.cursor_holds(), "cursor after {:?}", op);
            prop_assert!(grid.scrollback_holds(), "scrollback after {:?}", op);
            prop_assert!(grid.cells_hold(), "cells after {:?}", op);
            let (lines, _) = screen.scrolled_since(0);
            prop_assert_eq!(lines.concat().len(), grid.history.len(), "whole characters");
        }
    }

    #[test]
    fn prop_a_split_anywhere_reads_the_same(
        bytes in vec(sequence(), 0..12).prop_map(|parts| parts.concat()),
        at in any::<prop::sample::Index>(),
    ) {
        let size = Size { rows: 5, cols: 9 };
        let (mut whole, mut split) = (Screen::new(size, 9), Screen::new(size, 9));
        let (head, tail) = bytes.split_at(at.index(bytes.len() + 1));
        // TODO(#868): a split inside a character loses the one after it, or draws a C1 control
        if cut_short(head) {
            return Ok(());
        }
        whole.feed(&bytes);
        split.feed(head);
        split.feed(tail);
        prop_assert_eq!(whole.snapshot(), split.snapshot());
        prop_assert_eq!(whole.history(99), split.history(99));
        prop_assert_eq!(whole.take_replies(), split.take_replies());
    }

    #[test]
    fn prop_a_resize_no_narrower_keeps_every_line(
        text in vec("[a-z]{0,8}", 0..12).prop_map(|lines| lines.join("\r\n")),
        sizes in vec((1_u16..9, 8_u16..12), 1..4),
    ) {
        let mut screen = Screen::new(Size { rows: 6, cols: 8 }, usize::MAX);
        screen.feed(text.as_bytes());
        let before = screen.history(usize::MAX);
        let mut widest = 8;
        for (rows, cols) in sizes {
            widest = widest.max(cols);
            screen.resize(Size { rows, cols: widest });
            prop_assert_eq!(&screen.history(usize::MAX), &before);
        }
    }

    #[test]
    fn prop_a_repaint_gives_the_same_screen(mut screen in screen(), ops in ops()) {
        for op in &ops {
            apply(&mut screen, op);
        }
        // TODO(#865): a drawn C1 control does not repaint
        if screen.text().contains(|c: char| c.is_control() && c != '\n') {
            return Ok(());
        }
        // TODO(#864): a cut wide character repaints one cell wider
        if severed(&screen.grid) || !screen.grid.wrap_holds() {
            return Ok(());
        }
        let mut again = Screen::new(screen.size(), 0);
        again.feed(screen.repaint().as_bytes());
        prop_assert_eq!(again.snapshot().rows, screen.snapshot().rows);
        prop_assert_eq!(again.snapshot().cursor, screen.snapshot().cursor);
    }
}

fn fed(rows: u16, cols: u16, parts: &[&[u8]]) -> Screen {
    let mut screen = Screen::new(Size { rows, cols }, 9);
    for part in parts {
        screen.feed(part);
    }
    screen
}

#[test]
fn prop_gaps_the_filed_counterexamples_still_stand() {
    // TODO(#863): expect "aaaaa\nb"
    assert_eq!(fed(3, 5, &[b"aaaaa\x1bEb"]).text(), "aaaaa\n\nb");
    // TODO(#864): expect the screen's own text
    let mut cut = fed(2, 6, &["a世".as_bytes()]);
    cut.resize(Size { rows: 2, cols: 2 });
    assert_eq!(fed(2, 2, &[cut.repaint().as_bytes()]).text(), "a\n世");
    // TODO(#864): expect the half left in the first cell not to count as whole
    let half = fed(1, 7, &["世\x1b[H\x1b[P".as_bytes()]);
    assert!(severed(&half.grid));
    let again = fed(1, 7, &[half.repaint().as_bytes()]);
    assert_ne!(again.snapshot().rows, half.snapshot().rows);
    // TODO(#865): expect "ab"
    assert_eq!(fed(1, 9, &[b"a\xc2", b"\x80b"]).text(), "a\u{80}b");
    // TODO(#868): expect "é é"
    assert_eq!(fed(1, 9, &[b"\xc3", b"\xa9 \xc3\xa9"]).text(), "éé");
    // TODO(#866): expect "1\n2\n3\n4$"
    let mut alt = fed(4, 9, &[b"1\r\n2\r\n3\r\n4$\x1b[?1049h"]);
    alt.resize(Size { rows: 2, cols: 9 });
    alt.feed(b"\x1b[?1049l");
    assert_eq!(alt.history(9), "1\n2");
}
