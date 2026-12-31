use shed_proto_machine::Kind;

use super::{ident, item, strip_any};

const ITEMS: [(&str, Kind); 2] = [("def ", Kind::Fn), ("class ", Kind::Class)];

pub(super) fn head(t: &str) -> Option<(Kind, String)> {
    let (rest, kind) = item(strip_any(t, &["async "]), &ITEMS)?;
    Some((kind, ident(rest)?))
}
