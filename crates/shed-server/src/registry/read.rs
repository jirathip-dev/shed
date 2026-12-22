use shed_core::Screen;
use shed_proto::{Cursor, ReadParams, ReadResult};

pub(super) fn read_screen(s: &Screen, p: &ReadParams, redacted: bool) -> ReadResult {
    let (visible, n, seq) = (s.text(), p.lines.unwrap_or(usize::MAX), s.scrolled());
    let screen = (visible.bytes()).fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let rows = |text: &str| u64::try_from(text.split('\n').count()).unwrap_or(u64::MAX);
    let mut read = ReadResult::default();
    read.cursor = Cursor { seq, screen };
    read.text = match p.since {
        Some(since) => {
            let (mut lines, lost) = s.scrolled_since(since.seq);
            read.changed = since.screen != screen;
            read.lost = (lost > 0).then_some(lost);
            let from = seq.saturating_sub(u64::try_from(lines.len()).unwrap_or(u64::MAX));
            let to = seq.saturating_add(if read.changed { rows(&visible) } else { 0 });
            lines.extend(read.changed.then_some(visible));
            if redacted {
                return ReadResult {
                    text: s.redacted(from, to),
                    ..read
                };
            }
            lines.join("\n")
        }
        None if p.history => {
            let (from, to) = s.history_span(n);
            if redacted {
                s.redacted(from, to)
            } else {
                s.history(n)
            }
        }
        None if redacted => {
            let (from, to) = s.text_span();
            s.redacted(
                to.saturating_sub(u64::try_from(n).unwrap_or(u64::MAX))
                    .max(from),
                to,
            )
        }
        None => last_lines(&visible, n),
    };
    read
}

pub(super) fn last_lines(text: &str, n: usize) -> String {
    let skip = text.lines().count().saturating_sub(n);
    text.lines().skip(skip).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::read_screen;
    use shed_core::{Screen, Size};
    use shed_proto::ReadParams;

    #[test]
    fn bug_838_a_limited_history_or_since_read_hides_a_secret_wrapped_from_rows_it_leaves_out() {
        let mut screen = Screen::new(Size { rows: 3, cols: 20 }, 100);
        screen.feed(b"start\r\n");
        let since = read_screen(&screen, &ReadParams::default(), true).cursor;
        screen.feed(b"https://x/?token=abcdefghijk0123456789xyz&x=1\r\nok");
        let read = |json: serde_json::Value| {
            let p = serde_json::from_value(json).unwrap();
            read_screen(&screen, &p, true).text
        };
        for (lines, history, since) in [
            (2, true, None),
            (3, true, None),
            (2, false, None),
            (3, false, None),
            (9, false, Some(since)),
        ] {
            let p = serde_json::json!({"name": "t", "lines": lines, "history": history, "since": since});
            let text = read(p);
            let at = format!("lines={lines} history={history} since={since:?}: {text:?}");
            assert!(!text.contains("efghijk") && !text.contains("0123"), "{at}");
            assert!(text.ends_with("\n&x=1\nok") || text == "&x=1\nok", "{at}");
        }
        let whole = read(serde_json::json!({"name": "t", "history": true}));
        assert_eq!(whole, "start\nhttps://x/?token=[redacted]\n\n&x=1\nok");
        let plain = read_screen(&screen, &ReadParams::default(), false).text;
        assert_eq!(plain, "defghijk0123456789xy\nz&x=1\nok");
    }

    #[test]
    fn bug_838_a_hard_break_a_future_cursor_or_a_wider_screen_keeps_a_secret_hidden() {
        let read = |screen: &Screen, json: serde_json::Value| {
            read_screen(screen, &serde_json::from_value(json).unwrap(), true).text
        };
        let mut hard = Screen::new(Size { rows: 3, cols: 20 }, 100);
        hard.feed(b"https://x/?state=abc\r\nabcdef0123456789abcd");
        assert_eq!(
            read(&hard, serde_json::json!({"name": "t", "lines": 1})),
            "[redacted]"
        );
        let mut screen = Screen::new(Size { rows: 1, cols: 20 }, 100);
        screen.feed(b"https://x/?token=abcdefghijk&x=1");
        let future = serde_json::json!({"name": "t", "since": {"seq": 100, "screen": 0}});
        assert_eq!(read(&screen, future.clone()), "&x=1");
        assert_eq!(read(&screen, serde_json::json!({"name": "t"})), "&x=1");
        screen.resize(Size { rows: 1, cols: 40 });
        for p in [
            serde_json::json!({"name": "t"}),
            serde_json::json!({"name": "t", "lines": 1, "history": true}),
            future,
        ] {
            assert_eq!(read(&screen, p.clone()), "&x=1", "{p}");
        }
        let plain = read_screen(&screen, &ReadParams::default(), false).text;
        assert_eq!(plain, "defghijk&x=1");
    }

    #[test]
    fn bug_838_a_lines_read_counts_rows_before_a_trailing_row_is_redacted_away() {
        let mut screen = Screen::new(Size { rows: 3, cols: 20 }, 100);
        screen.feed(b"https://x/?token=abcdefghijk0123456789xy");
        let read = |json: serde_json::Value| {
            read_screen(&screen, &serde_json::from_value(json).unwrap(), true).text
        };
        assert_eq!(read(serde_json::json!({"name": "t", "lines": 1})), "");
        assert_eq!(
            read(serde_json::json!({"name": "t", "lines": 2})),
            "https://x/?token=[redacted]\n"
        );
    }
}
