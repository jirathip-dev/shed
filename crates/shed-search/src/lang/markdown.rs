use shed_proto_machine::{Kind, Symbol};

use super::Row;

pub(super) fn outline(rows: &[Row<'_>]) -> Vec<Symbol> {
    let heads: Vec<(usize, usize, String)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let level = r.text.chars().take_while(|&c| c == '#').count();
            let rest = r.text.get(level..)?;
            let heading =
                !r.skipped && r.indent <= 3 && (1..=6).contains(&level) && rest.starts_with(' ');
            heading.then(|| {
                (
                    i,
                    level,
                    rest.trim().trim_end_matches('#').trim().to_owned(),
                )
            })
        })
        .collect();
    let mut prev_non_empty = vec![0usize; rows.len()];
    let mut last_filled = 0usize;
    for (i, r) in rows.iter().enumerate() {
        if !r.text.is_empty() {
            last_filled = i;
        }
        if let Some(slot) = prev_non_empty.get_mut(i) {
            *slot = last_filled;
        }
    }
    let mut next_at = vec![rows.len(); heads.len()];
    let mut mono: Vec<usize> = Vec::new();
    for (n, &(at, level, _)) in heads.iter().enumerate() {
        while let Some(&prev) = mono.last() {
            if heads.get(prev).is_some_and(|h| h.1 >= level) {
                mono.pop();
                if let Some(slot) = next_at.get_mut(prev) {
                    *slot = at;
                }
            } else {
                break;
            }
        }
        mono.push(n);
    }
    let mut open: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(heads.len());
    for (n, (at, level, name)) in heads.iter().enumerate() {
        let next = next_at.get(n).copied().unwrap_or(rows.len());
        let end = if next > *at {
            prev_non_empty
                .get(next - 1)
                .copied()
                .unwrap_or(*at)
                .max(*at)
        } else {
            *at
        };
        while open.last().is_some_and(|l| l >= level) {
            open.pop();
        }
        out.push(Symbol {
            kind: Kind::Section,
            name: name.clone(),
            start: at.saturating_add(1),
            end: end.saturating_add(1),
            depth: open.len(),
        });
        open.push(*level);
    }
    out
}
