use shed_proto::{Kind, Symbol};

pub(crate) fn symbol(kind: Kind, name: &str, start: usize, end: usize, depth: usize) -> Symbol {
    Symbol {
        kind,
        name: name.into(),
        start,
        end,
        depth,
    }
}
