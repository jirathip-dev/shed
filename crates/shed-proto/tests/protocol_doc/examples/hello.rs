use serde_json::{Value, to_value};
use shed_proto::PROTOCOL;

pub(crate) fn example() -> (Value, Value) {
    let hello = || to_value(crate::peer("4254d78", PROTOCOL)).unwrap();
    (hello(), hello())
}
