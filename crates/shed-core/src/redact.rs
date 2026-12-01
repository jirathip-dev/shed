use unicode_width::{UnicodeWidthChar, UnicodeWidthStr as _};

const SECRET_KEYS: [&str; 4] = ["token", "secret", "password", "key"];

fn tokenish(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.+=~".contains(c)
}

fn is_token(run: &str) -> bool {
    run.len() >= 20
        && run.contains(|c: char| c.is_ascii_digit())
        && run.contains(|c: char| c.is_ascii_alphabetic())
}

fn link(word: &str, out: &mut String) {
    for part in word.split_inclusive(['?', '&', '#']) {
        match part.split_once('=') {
            Some((k, v))
                if SECRET_KEYS
                    .iter()
                    .any(|s| k.to_ascii_lowercase().contains(s)) =>
            {
                let end = v.trim_end_matches(['&', '#']);
                out.extend([k, "=[redacted]", v.strip_prefix(end).unwrap_or_default()]);
            }
            _ => out.push_str(part),
        }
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

/// `text` with anything that looks like a token replaced by `[redacted]`: a run of 20 or more token characters
#[must_use]
pub fn redact(text: &str, cols: Option<u16>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut wrapped = false;
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let row = line.strip_suffix('\n').unwrap_or(line);
        let mut in_link = false;
        for word in line.split_inclusive(char::is_whitespace) {
            let bare = word.trim_end();
            in_link = std::mem::take(&mut wrapped)
                || bare.starts_with("https://")
                || bare.starts_with("http://");
            if in_link {
                link(bare, &mut out);
            } else {
                words(bare, &mut out);
            }
            out.push_str(word.strip_prefix(bare).unwrap_or_default());
        }
        let next_wide = lines
            .peek()
            .and_then(|next| next.chars().next())
            .and_then(UnicodeWidthChar::width)
            == Some(2);
        wrapped = in_link
            && row.trim_end() == row
            && cols.is_some_and(|c| {
                let (cols, width) = (usize::from(c), row.width());
                width == cols || (next_wide && width + 1 == cols)
            });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::redact;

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
}
