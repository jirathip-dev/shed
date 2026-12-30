use shed_proto_machine::{Kind, Symbol};

use super::Row;

pub(super) fn outline(rows: &[Row<'_>]) -> Vec<Symbol> {
    let mut out: Vec<Symbol> = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    for (n, r) in (1..).zip(rows) {
        if let Some((level, name)) = heading(r) {
            while open.last().is_some_and(|&(above, _)| above >= level) {
                open.pop();
            }
            let depth = open.len();
            open.push((level, out.len()));
            out.push(Symbol {
                kind: Kind::Section,
                name,
                start: n,
                end: n,
                depth,
            });
        }
        if !r.text.is_empty() {
            for &(_, at) in &open {
                if let Some(section) = out.get_mut(at) {
                    section.end = n;
                }
            }
        }
    }
    out
}

fn heading(r: &Row<'_>) -> Option<(usize, String)> {
    let level = r.text.chars().take_while(|&c| c == '#').count();
    let rest = r.text.get(level..)?;
    let heading = !r.skipped && r.indent <= 3 && (1..=6).contains(&level) && rest.starts_with(' ');
    heading.then(|| (level, rest.trim().trim_end_matches('#').trim().to_owned()))
}
