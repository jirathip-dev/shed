mod markdown;
mod python;
mod rust;
mod script;

use shed_proto_machine::{Kind, Lang, Symbol};

/// The language of a path, by its extension.
#[must_use]
pub fn of(path: &str) -> Lang {
    let ext = path.rsplit_once('.').map_or("", |(_, ext)| ext);
    if ext.eq_ignore_ascii_case("rs") {
        Lang::Rust
    } else if ext.eq_ignore_ascii_case("ts")
        || ext.eq_ignore_ascii_case("tsx")
        || ext.eq_ignore_ascii_case("mts")
        || ext.eq_ignore_ascii_case("cts")
    {
        Lang::Typescript
    } else if ext.eq_ignore_ascii_case("js")
        || ext.eq_ignore_ascii_case("jsx")
        || ext.eq_ignore_ascii_case("mjs")
        || ext.eq_ignore_ascii_case("cjs")
    {
        Lang::Javascript
    } else if ext.eq_ignore_ascii_case("py") || ext.eq_ignore_ascii_case("pyi") {
        Lang::Python
    } else if ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown") {
        Lang::Markdown
    } else if ext.eq_ignore_ascii_case("toml") {
        Lang::Toml
    } else {
        Lang::Text
    }
}

struct Row<'a> {
    indent: usize,
    text: &'a str,
    skipped: bool,
}

struct Open {
    end: usize,
    kind: Kind,
    min_indent: usize,
}

struct Lookahead {
    next_non_empty: Vec<Option<usize>>,
    next_non_brace: Vec<Option<usize>>,
}

impl Lookahead {
    fn build(rows: &[Row<'_>], need_non_brace: bool) -> Self {
        let mut next_non_empty = vec![None; rows.len()];
        let mut next = None;
        for (i, r) in rows.iter().enumerate().rev() {
            if let Some(slot) = next_non_empty.get_mut(i) {
                *slot = next;
            }
            if !r.text.is_empty() {
                next = Some(i);
            }
        }
        let next_non_brace = if need_non_brace {
            let mut out = vec![None; rows.len()];
            let mut next_b = None;
            for (i, r) in rows.iter().enumerate().rev() {
                if let Some(slot) = out.get_mut(i) {
                    *slot = next_b;
                }
                if !r.text.is_empty() && r.text != "{" {
                    next_b = Some(i);
                }
            }
            out
        } else {
            Vec::new()
        };
        Self {
            next_non_empty,
            next_non_brace,
        }
    }
}

/// A text's symbols in file order; pure, text in and symbols out.
#[must_use]
pub fn outline(lang: Lang, text: &str) -> Vec<Symbol> {
    let rows = rows(lang, text);
    if lang == Lang::Markdown {
        return markdown::outline(&rows);
    }
    let look = Lookahead::build(&rows, lang == Lang::Text);
    let mut out: Vec<(Symbol, usize)> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let mut section: Option<usize> = None;
    let mut last_code: Option<usize> = None;
    let mut last_non_empty: Option<usize> = None;
    for (i, r) in rows.iter().enumerate() {
        while open.last().is_some_and(|o| o.end < i) {
            open.pop();
        }
        let prev_code = last_code;
        if !r.text.is_empty() {
            last_non_empty = Some(i);
            if !comment(lang, r.text) {
                last_code = Some(i);
            }
        }
        let head = find_head(lang, &rows, &look, &open, i, r);
        if !r.text.is_empty() {
            for o in &mut open {
                o.min_indent = o.min_indent.min(r.indent);
            }
        }
        let Some((kind, name)) = head else { continue };
        if kind == Kind::Section {
            push_section(&mut out, &mut section, prev_code, i, rows.len(), name);
            continue;
        }
        if section.is_some() {
            continue;
        }
        let end = block_end(lang, &rows, &look.next_non_empty, i);
        let start = comment_start(lang, &rows, &out, i);
        let depth = open.len();
        out.push((
            Symbol {
                kind,
                name,
                start: start.saturating_add(1),
                end: end.saturating_add(1),
                depth,
            },
            i.saturating_add(1),
        ));
        open.push(Open {
            end,
            kind,
            min_indent: usize::MAX,
        });
    }
    if let Some((s, _)) = section.and_then(|last| out.get_mut(last)) {
        s.end = last_non_empty.map_or(1, |l| l.saturating_add(1));
    }
    out.into_iter().map(|(s, _)| s).collect()
}

fn find_head(
    lang: Lang,
    rows: &[Row<'_>],
    look: &Lookahead,
    open: &[Open],
    i: usize,
    r: &Row<'_>,
) -> Option<(Kind, String)> {
    if r.text.is_empty() || r.skipped {
        return None;
    }
    let parent = open.last();
    let nests = |k| matches!(k, Kind::Impl | Kind::Trait | Kind::Mod | Kind::Class);
    if parent.is_some_and(|o| !nests(o.kind)) {
        return None;
    }
    match lang {
        Lang::Rust => rust::head(r.text).filter(|_| !r.text.starts_with("//")),
        Lang::Typescript | Lang::Javascript => {
            let class = parent.filter(|o| o.kind == Kind::Class);
            let member = class.is_some_and(|o| o.min_indent >= r.indent);
            let fits = class.is_none() || member;
            script::head(r.text, member).filter(|_| fits && !comment(lang, r.text))
        }
        Lang::Python => python::head(r.text),
        Lang::Toml => table(r),
        Lang::Markdown | Lang::Text => block(rows, &look.next_non_brace, i),
    }
}

fn push_section(
    out: &mut Vec<(Symbol, usize)>,
    section: &mut Option<usize>,
    prev_code: Option<usize>,
    i: usize,
    total_rows: usize,
    name: String,
) {
    if let Some(prev) = section.replace(out.len())
        && let Some((s, _)) = out.get_mut(prev)
    {
        s.end = prev_code.map_or(i, |l| l.saturating_add(1));
    }
    let start = i.saturating_add(1);
    out.push((
        Symbol {
            kind: Kind::Section,
            name,
            start,
            end: total_rows,
            depth: 0,
        },
        start,
    ));
}

fn comment_start(lang: Lang, rows: &[Row<'_>], out: &[(Symbol, usize)], i: usize) -> usize {
    let floor = out
        .last()
        .map_or(0, |(s, head)| if s.end <= i { s.end } else { *head });
    let mut start = i;
    while start > floor
        && rows
            .get(start.saturating_sub(1))
            .is_some_and(|l| !l.text.is_empty() && comment(lang, l.text))
    {
        start = start.saturating_sub(1);
    }
    start
}

fn rows(lang: Lang, text: &str) -> Vec<Row<'_>> {
    let mut inside = false;
    text.lines()
        .map(|line| {
            let text = line.trim();
            let toggles = match lang {
                Lang::Markdown => usize::from(text.starts_with("```") || text.starts_with("~~~")),
                Lang::Python => text.matches("\"\"\"").count() + text.matches("'''").count(),
                _ => 0,
            };
            let skipped = inside || (lang == Lang::Markdown && toggles > 0);
            if toggles % 2 == 1 {
                inside = !inside;
            }
            let indent = line.len() - line.trim_start().len();
            Row {
                indent,
                text,
                skipped,
            }
        })
        .collect()
}

fn comment(lang: Lang, t: &str) -> bool {
    let marks: &[&str] = match lang {
        Lang::Rust => &["//", "#[", "#!["],
        Lang::Typescript | Lang::Javascript => &["//", "/*", "*", "@"],
        Lang::Python => &["#", "@"],
        Lang::Markdown => &[],
        Lang::Toml => &["#"],
        Lang::Text => &["#", "//", "/*", "*", "--", ";"],
    };
    marks.iter().any(|m| t.starts_with(m))
}

fn block_end(lang: Lang, rows: &[Row<'_>], next_non_empty: &[Option<usize>], at: usize) -> usize {
    let Some(&Row {
        indent, text: head, ..
    }) = rows.get(at)
    else {
        return at;
    };
    let py = lang == Lang::Python;
    let one_line = head.ends_with(';')
        || (head.contains('{') && head.trim_end_matches([',', ';']).ends_with('}'));
    if !py && one_line {
        return at;
    }
    let (mut last, mut body) = (at, false);
    let mut bracketed = !py && head.ends_with(['{', '(', '[']);
    for (i, r) in rows.iter().enumerate().skip(at.saturating_add(1)) {
        let t = r.text;
        if r.skipped {
            last = i;
        }
        if t.is_empty() || r.skipped {
            continue;
        }
        if r.indent > indent {
            (last, body) = (i, true);
            continue;
        }
        let closer = t.starts_with(['}', ')', ']']);
        let opener = t.ends_with(['{', '(', '[']) || (py && t.ends_with(':'));
        if closer && (opener || (py && !body)) {
            last = i;
            continue;
        }
        if closer && !py {
            let next = next_non_empty
                .get(i)
                .copied()
                .flatten()
                .and_then(|j| rows.get(j));
            let goes_on = |l: &Row<'_>| l.text == "{" || l.text.starts_with("where");
            if next.is_some_and(|l| l.indent == indent && goes_on(l)) {
                last = i;
                continue;
            }
            return i;
        }
        if !py && (t == "{" || bracketed || (!body && t.starts_with("where"))) {
            bracketed |= t == "{";
            last = i;
            continue;
        }
        if py && body && r.indent == indent && comment(lang, t) && !t.starts_with('@') {
            continue;
        }
        break;
    }
    while last > at
        && rows
            .get(last)
            .is_some_and(|r| r.indent <= indent && comment(lang, r.text))
    {
        last = last.saturating_sub(1);
    }
    last
}

fn table(r: &Row<'_>) -> Option<(Kind, String)> {
    let t = r.text;
    let name = t.trim_matches(['[', ']']).to_owned();
    (r.indent == 0 && t.starts_with('[') && t.ends_with(']')).then_some((Kind::Section, name))
}

fn block(rows: &[Row<'_>], next_non_brace: &[Option<usize>], at: usize) -> Option<(Kind, String)> {
    let r = rows.get(at)?;
    let named = r
        .text
        .starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '"');
    if r.indent > 0 || comment(Lang::Text, r.text) || !named {
        return None;
    }
    let next = next_non_brace
        .get(at)
        .copied()
        .flatten()
        .and_then(|j| rows.get(j));
    if next.is_none_or(|l| l.indent == 0) {
        return None;
    }
    let name: String = r
        .text
        .trim_end_matches(['{', ':', '(', '[', '=', ' '])
        .chars()
        .take(80)
        .collect();
    (!name.is_empty()).then_some((Kind::Block, name))
}

fn ident(s: &str) -> Option<String> {
    let name: String = s
        .chars()
        .take_while(|&c| c.is_alphanumeric() || c == '_' || c == '$')
        .collect();
    (!name.is_empty()).then_some(name)
}

fn strip_any<'a>(mut s: &'a str, words: &[&str]) -> &'a str {
    while let Some(rest) = words.iter().find_map(|w| s.strip_prefix(w)) {
        s = rest.trim_start();
    }
    s
}
