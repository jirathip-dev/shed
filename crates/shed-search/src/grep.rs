use std::collections::HashMap;

use shed_proto_machine::{GrepLine, Group, Symbol};

use crate::matcher::{Hit, text};

pub(crate) fn group(symbols: &[Symbol], hay: &[u8], hits: Vec<Hit>, max: usize) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut group_idx: HashMap<Option<usize>, usize> = HashMap::new();
    let mut active: Vec<(usize, &Symbol)> = Vec::new();
    let mut sym_idx = 0usize;
    for hit in hits {
        let line = clip(
            text(hay, &hit.bytes).into_owned(),
            hit.n,
            hit.bytes.len(),
            max,
        );
        while let Some(sym) = symbols.get(sym_idx) {
            if sym.start > hit.n {
                break;
            }
            if sym.end >= hit.n {
                active.push((sym_idx, sym));
            }
            sym_idx += 1;
        }
        active.retain(|(_, s)| s.end >= hit.n);
        let key = active.last().map(|&(idx, _)| idx);
        if let Some(&gi) = group_idx.get(&key)
            && let Some(g) = groups.get_mut(gi)
        {
            g.lines.push(line);
        } else {
            let gi = groups.len();
            group_idx.insert(key, gi);
            let scope = active.iter().map(|&(_, s)| s.clone()).collect();
            groups.push(Group {
                scope,
                lines: vec![line],
            });
        }
    }
    groups
}

fn clip(mut text: String, n: usize, length: usize, max: usize) -> GrepLine {
    let clipped = length > max;
    if clipped {
        text.truncate(text.floor_char_boundary(max));
    }
    GrepLine {
        n,
        text,
        clipped,
        length: clipped.then_some(length),
    }
}
