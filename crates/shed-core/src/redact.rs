use crate::screen::cells;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Wrap {
    #[default]
    Hard,
    Loose,
    Soft,
}

const SECRET_KEYS: [&str; 4] = ["token", "secret", "password", "key"];

fn tokenish(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.+=~".contains(c)
}

fn is_token(run: &str) -> bool {
    run.len() >= 20
        && run.contains(|c: char| c.is_ascii_digit())
        && run.contains(|c: char| c.is_ascii_alphabetic())
}

fn assignment(part: &str) -> Option<(usize, usize)> {
    let (k, v) = part.split_once('=')?;
    SECRET_KEYS
        .iter()
        .any(|s| k.to_ascii_lowercase().contains(s))
        .then(|| {
            (
                k.len() + 1,
                k.len() + 1 + v.trim_end_matches(['&', '#']).len(),
            )
        })
}

fn secrets(rows: &[&str]) -> Vec<(usize, usize)> {
    let url = rows.concat();
    let mut found = Vec::new();
    let mut at = 0;
    for part in url.split_inclusive(['?', '&', '#']) {
        found.extend(assignment(part).map(|(s, e)| (at + s, at + e)));
        at += part.len();
    }
    let delims: Vec<usize> = url.match_indices(['?', '&', '#']).map(|(i, _)| i).collect();
    let equals: Vec<usize> = url.match_indices('=').map(|(i, _)| i).collect();
    let (mut d, mut q, mut seen) = (0, 0, None);
    at = 0;
    for row in rows {
        while delims.get(d).is_some_and(|&i| i < at) {
            d += 1;
        }
        while equals.get(q).is_some_and(|&i| i < at) {
            q += 1;
        }
        let end = delims.get(d).map_or(url.len(), |&i| i + 1);
        if let Some(&eq) = equals.get(q)
            && eq < end
            && seen != Some(eq)
        {
            seen = Some(eq);
            let part = url.get(at..end).unwrap_or_default();
            found.extend(assignment(part).map(|(s, e)| (at + s, at + e)));
        }
        at += row.len();
    }
    found.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(found.len());
    for (s, e) in found {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
}

fn link(rows: &[&str], out: &mut String) {
    let secrets = secrets(rows);
    let (mut hide, mut mark, mut at) = (0, 0, 0);
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for c in row.chars() {
            let end = at + c.len_utf8();
            while secrets.get(hide).is_some_and(|&(_, e)| e <= at) {
                hide += 1;
            }
            if secrets.get(hide).is_none_or(|&(s, _)| s > at) {
                out.push(c);
            }
            while secrets.get(mark).is_some_and(|&(s, _)| s < end) {
                mark += 1;
            }
            if secrets.get(mark).is_some_and(|&(s, _)| s == end) {
                out.push_str("[redacted]");
                mark += 1;
            }
            at = end;
        }
    }
}

fn head(rows: &[&str]) -> String {
    rows.iter().flat_map(|r| r.chars()).take(8).collect()
}

fn is_link(head: &str) -> bool {
    head.starts_with("https://") || head.starts_with("http://")
}

fn opens_link(head: &str) -> bool {
    !head.is_empty() && ("https://".starts_with(head) || "http://".starts_with(head))
}

fn flush(rows: &[&str], cut: bool, out: &mut String) {
    if is_link(&head(rows)) {
        if cut {
            let mut hidden = String::new();
            link(rows, &mut hidden);
            words(&hidden, out);
        } else {
            link(rows, out);
        }
        return;
    }
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        words(row, out);
    }
}

fn words(word: &str, out: &mut String) {
    let mut run = String::new();
    for c in word.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(|&c| tokenish(c)) {
            run.push(c);
            continue;
        }
        out.push_str(if is_token(&run) { "[redacted]" } else { &run });
        run.clear();
        out.extend(c);
    }
}

fn abandon(rows: &mut Vec<&str>, next: &str, cut: bool, out: &mut String) {
    let head: String = head(rows).chars().chain(next.chars()).take(8).collect();
    if rows.is_empty() || is_link(&head) || opens_link(&head) {
        return;
    }
    flush(rows, cut, out);
    out.push('\n');
    rows.clear();
}

fn full(row: &str, next: Option<&str>, cols: Option<u16>) -> bool {
    let next_wide = next.and_then(|n| n.chars().next()).map(cells) == Some(2);
    row.trim_end() == row
        && cols.is_some_and(|c| {
            let (cols, width) = (usize::from(c), row.chars().map(cells).sum::<usize>());
            width == cols || (next_wide && width + 1 == cols)
        })
}

/// `text` with anything that looks like a token replaced by `[redacted]`: a run of 20 or more token characters
#[must_use]
pub fn redact(text: &str, cols: Option<u16>) -> String {
    redact_rows(text, 0, |_, row, next| {
        if full(row, next, cols) {
            Wrap::Soft
        } else {
            Wrap::Hard
        }
    })
}

pub(crate) fn redact_rows(
    text: &str,
    skip: usize,
    wraps: impl Fn(usize, &str, Option<&str>) -> Wrap,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rows: Vec<&str> = Vec::new();
    let mut cut = false;
    let mut lines = text.split_inclusive('\n').enumerate().peekable();
    while let Some((i, line)) = lines.next() {
        let row = line.strip_suffix('\n').unwrap_or(line);
        let wrap = wraps(i, row, lines.peek().map(|&(_, next)| next));
        let mut parts = line.split_inclusive(char::is_whitespace).peekable();
        while let Some(word) = parts.next() {
            let bare = word.trim_end();
            let gap = word.strip_prefix(bare).unwrap_or_default();
            let run_on = wrap != Wrap::Hard && gap == "\n" && parts.peek().is_none();
            abandon(&mut rows, bare, cut, &mut out);
            if rows.is_empty() {
                cut = i < skip;
            }
            if rows.is_empty() && !is_link(bare) && !(run_on && opens_link(bare)) {
                words(bare, &mut out);
            } else {
                rows.push(bare);
                let head = head(&rows);
                if run_on && (is_link(&head) || opens_link(&head)) {
                    cut |= wrap == Wrap::Loose;
                    continue;
                }
                flush(&rows, cut, &mut out);
                rows.clear();
            }
            out.push_str(gap);
        }
    }
    if !rows.is_empty() {
        flush(&rows, cut, &mut out);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod props;

#[cfg(test)]
mod tests {
    use super::redact;
    use crate::{Screen, Size};

    #[test]
    fn redacts_tokens_keeps_words_paths_codes_and_links() {
        let token = format!("sk-{}", "a1".repeat(12));
        let jwt = format!("eyJ{}.{}", "x7".repeat(10), "y8".repeat(10));
        let screen = format!(
            "token: {token}\nid {jwt}.\nOpen https://example.com/auth?client_id=abc&state=s1&access_token={token}#x\ncode ABCD-1234 in ~/.config/shed\n"
        );
        assert_eq!(
            redact(&screen, None),
            "token: [redacted]\nid [redacted]\nOpen https://example.com/auth?client_id=abc&state=s1&access_token=[redacted]#x\ncode ABCD-1234 in ~/.config/shed\n"
        );
        let long_link = format!("https://example.com/a?code_challenge={}", "Q9".repeat(20));
        assert_eq!(redact(&long_link, None), long_link);
        assert_eq!(
            redact("Logged in using ChatGPT", None),
            "Logged in using ChatGPT"
        );
    }

    #[test]
    fn a_short_run_a_run_of_letters_and_a_run_of_digits_stay() {
        let digits = "1".repeat(30);
        let letters = "a".repeat(30);
        let text = format!("{digits} {letters} abc123 \"{}\"", "b2".repeat(10));
        assert_eq!(
            redact(&text, None),
            format!("{digits} {letters} abc123 \"[redacted]\"")
        );
    }

    #[test]
    fn a_google_sign_in_link_stays_whole_even_wrapped_across_screen_rows() {
        let link = "https://accounts.google.com/o/oauth2/v2/auth?redirect_uri=http%3A%2F%2F127.0.0.1%3A57865%2Fauth%2Faicode&access_type=offline&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fcloud-platform%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fuserinfo.email&code_challenge=Xk3vQ9mB2rT7wLpZ8nY4cF6hJ1sD5gA0eU2iO3kP7qW&code_challenge_method=S256&state=9f2c4e7a1b3d5f6e8a0c2b4d6f8e1a3c&response_type=code&client_id=123456789012-a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6.apps.googleusercontent.com";
        let printed = format!("Open the following link to authenticate the ACP server: {link}");
        assert_eq!(redact(&printed, None), printed);
        let rows: Vec<String> = printed
            .chars()
            .collect::<Vec<_>>()
            .chunks(80)
            .map(String::from_iter)
            .collect();
        let screen = rows.join("\n");
        assert_eq!(redact(&screen, Some(80)), screen);
        let token = format!(
            "https://example.com/cb?state=s1&access_token={}",
            "a1".repeat(12)
        );
        assert_eq!(
            redact(&token, None),
            "https://example.com/cb?state=s1&access_token=[redacted]"
        );
    }

    #[test]
    fn a_link_row_short_of_the_terminal_width_does_not_run_on() {
        let token = format!("sk-{}", "a1".repeat(12));
        let screen = format!("Open https://example.com/cb?state=s1\n{token}\nok");
        let shown = "Open https://example.com/cb?state=s1\n[redacted]\nok";
        assert_eq!(redact(&screen, Some(80)), shown);
        assert_eq!(redact(&screen, None), shown);
        let row = "https://example.com/a?b=xy中文";
        let wrapped = format!("{row}\n{token}");
        assert_eq!(redact(&wrapped, Some(30)), wrapped);
    }

    #[test]
    fn a_link_row_one_short_because_a_wide_char_wrapped_still_runs_on() {
        let token = format!("sk-{}", "a1".repeat(12));
        let screen = format!("https://example.com/a?b=xyzzz\n中{token}");
        assert_eq!(redact(&screen, Some(30)), screen);
        let narrow = format!("https://example.com/a?b=xyzzz\n!{token}");
        assert_eq!(
            redact(&narrow, Some(30)),
            "https://example.com/a?b=xyzzz\n![redacted]"
        );
    }

    #[test]
    fn bug_838_a_secret_key_or_value_wrapped_at_any_column_stays_redacted() {
        let secret = "sk_live_0123456789abcdef9876543210";
        for key in ["access_token", "client_secret", "password", "api_key"] {
            let url = format!("https://example.com/cb?x=1&{key}={secret}&state=ok");
            let whole = redact(&url, None);
            assert_eq!(
                whole,
                format!("https://example.com/cb?x=1&{key}=[redacted]&state=ok")
            );
            for cols in 8..=url.len() {
                let screen = url
                    .as_bytes()
                    .chunks(cols)
                    .map(|c| std::str::from_utf8(c).unwrap())
                    .collect::<Vec<_>>()
                    .join("\n");
                let cols16 = u16::try_from(cols).unwrap();
                let shown = redact(&screen, Some(cols16));
                assert_eq!(shown.replace('\n', ""), whole, "{key} cols={cols}");
                assert_eq!(
                    shown.lines().count(),
                    screen.lines().count(),
                    "{key} cols={cols}"
                );
                for tail in 0..secret.len() - 4 {
                    assert!(
                        !shown.contains(&secret[tail..]),
                        "{key} cols={cols}: {shown}"
                    );
                }
            }
        }
        let split_value =
            "https://example.com/cb?access_token=abcd\nef0123456789ghij9876543210&state=ok";
        assert_eq!(
            redact(split_value, Some(40)),
            "https://example.com/cb?access_token=[redacted]\n&state=ok"
        );
        let split_key =
            "https://example.com/a?x=1&access_to\nken=sk_live_0123456789abcdef9876543210";
        assert_eq!(
            redact(split_key, Some(35)),
            "https://example.com/a?x=1&access_to\nken=[redacted]"
        );
        assert_eq!(
            redact(&format!("{split_key}\n"), Some(35))
                .matches('\n')
                .count(),
            2
        );
    }

    #[test]
    fn bug_838_a_link_whose_scheme_wraps_at_any_start_column_stays_redacted() {
        let secret = "abcdefghijk0123456789";
        for scheme in ["https://", "http://"] {
            let url = format!("{scheme}x.co/?access_token={secret}&state=ok");
            let whole = redact(&url, None);
            for cols in 8..=24 {
                for pad in 0..cols {
                    let lead = if pad == 0 {
                        String::new()
                    } else {
                        format!("{} ", "o".repeat(pad - 1))
                    };
                    let printed = format!("{lead}{url}");
                    let screen = printed
                        .as_bytes()
                        .chunks(cols)
                        .map(|c| std::str::from_utf8(c).unwrap())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let shown = redact(&screen, Some(u16::try_from(cols).unwrap()));
                    let at = format!("{scheme} cols={cols} pad={pad}: {shown}");
                    assert_eq!(shown.replace('\n', ""), format!("{lead}{whole}"), "{at}");
                    assert_eq!(shown.lines().count(), screen.lines().count(), "{at}");
                    assert!(!shown.contains("0123"), "{at}");
                }
            }
        }
        assert_eq!(
            redact(
                "Open this link: http\ns://x.co/?access_tok\nen=abcdefghijk&state\n=ok",
                Some(20)
            ),
            "Open this link: http\ns://x.co/?access_tok\nen=[redacted]&state\n=ok"
        );
    }

    #[test]
    fn a_word_like_a_scheme_at_a_full_row_end_stays_words() {
        let token = format!("sk-{}", "a1".repeat(12));
        assert_eq!(redact("see http\nstuff ok", Some(8)), "see http\nstuff ok");
        assert_eq!(
            redact(&format!("go: htt\n{token}"), Some(7)),
            "go: htt\n[redacted]"
        );
        assert_eq!(redact("a htt", Some(5)), "a htt");
    }

    #[test]
    fn bug_838_a_rendered_screen_hides_secrets_after_a_failed_scheme_an_emoji_or_a_row_join() {
        for (cols, printed, shown) in [
            (
                24,
                "Use this protocol:  http\r\nhttps://x/?token=abc",
                "Use this protocol:  http\nhttps://x/?token=[redacted]",
            ),
            (
                24,
                "\u{1f469}\u{200d}\u{1f4bb} https://x/?token=abcdefghi&x=1",
                "\u{1f469}\u{200d}\u{1f4bb} https://x/?token=[redacted]\n&x=1",
            ),
            (
                20,
                "https://x/?state=abc\r\ntoken=abc",
                "https://x/?state=abc\ntoken=[redacted]",
            ),
        ] {
            let mut screen = Screen::new(Size { rows: 6, cols }, 0);
            screen.feed(printed.as_bytes());
            assert_eq!(redact(&screen.text(), Some(cols)), shown, "{printed:?}");
        }
    }

    fn rows(text: &str, cols: usize) -> String {
        let bytes = text.as_bytes().chunks(cols);
        let rows: Vec<&str> = bytes.map(|c| std::str::from_utf8(c).unwrap()).collect();
        rows.join("\n")
    }

    #[test]
    fn bug_838_a_long_wrapped_link_is_scanned_once() {
        for count in [4000, 8000] {
            let plain = rows(&format!("https://{}", "a".repeat(count * 80 - 8)), 80);
            assert_eq!(redact(&plain, Some(80)), plain);
            let secret = rows(&format!("https://x/?token={}", "b7".repeat(count * 40)), 80);
            let shown = redact(&secret, Some(80));
            assert_eq!(shown.split('\n').count(), secret.split('\n').count());
            assert!(shown.starts_with("https://x/?token=[redacted]\n") && !shown.contains("b7"));
        }
    }

    #[test]
    fn many_secret_params_redact_each_one() {
        let url = format!("https://x/?{}", "key=a&".repeat(5000));
        let shown = redact(&url, None);
        assert_eq!(shown.matches("key=[redacted]&").count(), 5000);
        assert!(!shown.contains("=a"));
    }
}
