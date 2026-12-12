fn value_at<'a>(rest: &'a str, key: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let at = rest.find(key)? + key.len();
    let (head, tail) = rest.split_at(at);
    let spaces = tail.len() - tail.trim_start_matches(' ').len();
    let (gap, tail) = tail.split_at(spaces);
    Some((head, gap, tail))
}

fn zero(s: &str, key: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((head, gap, tail)) = value_at(rest, key) {
        out.push_str(head);
        out.push_str(gap);
        let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        out.push_str(if digits > 0 { "0" } else { "" });
        rest = &tail[digits..];
    }
    out + rest
}

fn run_ids(s: &str, key: &str, quote: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((head, gap, tail)) = value_at(rest, key) {
        out.push_str(head);
        out.push_str(gap);
        let hex = tail.strip_prefix(quote).and_then(|t| t.get(..12));
        let made = hex.filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
        let end = quote.len() + 12;
        rest = match made {
            Some(_) if tail[end..].starts_with(['"', ')']) => {
                out.push_str(quote);
                out.push_str("$RUN");
                &tail[end..]
            }
            _ => tail,
        };
    }
    out + rest
}

pub fn steady(s: &str) -> String {
    let s = zero(&zero(s, "\"pid\":"), "\"since\":");
    run_ids(&run_ids(&s, "\"id\":", "\""), "(run", "")
}
