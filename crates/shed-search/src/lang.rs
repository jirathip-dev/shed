mod markdown;
mod python;
mod rust;
mod script;

use shed_proto_machine::{Kind, Lang, Symbol};

const EXTENSIONS: [(Lang, &[&str]); 6] = [
    (Lang::Rust, &["rs"]),
    (Lang::Typescript, &["ts", "tsx", "mts", "cts"]),
    (Lang::Javascript, &["js", "jsx", "mjs", "cjs"]),
    (Lang::Python, &["py", "pyi"]),
    (Lang::Markdown, &["md", "markdown"]),
    (Lang::Toml, &["toml"]),
];

/// The language of a path, by its extension.
#[must_use]
pub fn of(path: &str) -> Lang {
    let ext = path.rsplit_once('.').map_or("", |(_, ext)| ext);
    let known = EXTENSIONS
        .iter()
        .find(|(_, all)| all.iter().any(|e| ext.eq_ignore_ascii_case(e)));
    known.map_or(Lang::Text, |(lang, _)| *lang)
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

type Next<'r, 't> = Vec<Option<&'r Row<'t>>>;

fn next_rows<'r, 't>(rows: &'r [Row<'t>], counts: impl Fn(&str) -> bool) -> Next<'r, 't> {
    let mut next = None;
    let mut out: Next<'r, 't> = (rows.iter().rev())
        .map(|r| {
            if counts(r.text) {
                next.replace(r)
            } else {
                next
            }
        })
        .collect();
    out.reverse();
    out
}

/// A text's symbols in file order; pure, text in and symbols out.
#[must_use]
pub fn outline(lang: Lang, text: &str) -> Vec<Symbol> {
    let rows = rows(lang, text);
    if lang == Lang::Markdown {
        return markdown::outline(&rows);
    }
    let next_filled = next_rows(&rows, |t| !t.is_empty());
    let next_body = match lang {
        Lang::Text => next_rows(&rows, |t| !t.is_empty() && t != "{"),
        _ => Vec::new(),
    };
    let mut out: Vec<(Symbol, usize)> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let (mut code, mut filled) = (0, 0);
    for (i, r) in rows.iter().enumerate() {
        let n = i.saturating_add(1);
        while open.last().is_some_and(|o| o.end < i) {
            open.pop();
        }
        let code_before = code;
        if !r.text.is_empty() {
            filled = n;
            if !comment(lang, r.text) {
                code = n;
            }
        }
        let head = find_head(lang, &open, r, next_body.get(i).copied().flatten());
        if !r.text.is_empty() {
            for o in &mut open {
                o.min_indent = o.min_indent.min(r.indent);
            }
        }
        let Some((kind, name)) = head else { continue };
        let (start, end) = if kind == Kind::Section {
            if let Some((section, _)) = out.last_mut() {
                section.end = code_before;
            }
            (i, i)
        } else {
            let start = comment_start(lang, &rows, &out, i);
            (start, block_end(lang, &rows, &next_filled, i))
        };
        let symbol = Symbol {
            kind,
            name,
            start: start.saturating_add(1),
            end: end.saturating_add(1),
            depth: open.len(),
        };
        out.push((symbol, n));
        open.push(Open {
            end,
            kind,
            min_indent: usize::MAX,
        });
    }
    if lang == Lang::Toml
        && let Some((section, _)) = out.last_mut()
    {
        section.end = filled;
    }
    out.into_iter().map(|(s, _)| s).collect()
}

fn find_head(
    lang: Lang,
    open: &[Open],
    r: &Row<'_>,
    next_body: Option<&Row<'_>>,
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
        Lang::Markdown | Lang::Text => block(r, next_body),
    }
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

fn block_end(lang: Lang, rows: &[Row<'_>], next_filled: &Next<'_, '_>, at: usize) -> usize {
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
            let next = next_filled.get(i).copied().flatten();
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

fn block(r: &Row<'_>, next: Option<&Row<'_>>) -> Option<(Kind, String)> {
    let named = r
        .text
        .starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '"');
    if r.indent > 0 || comment(Lang::Text, r.text) || !named {
        return None;
    }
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

fn item<'a>(s: &'a str, items: &[(&str, Kind)]) -> Option<(&'a str, Kind)> {
    let mut items = items.iter();
    items.find_map(|(word, kind)| Some((s.strip_prefix(word)?, *kind)))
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
