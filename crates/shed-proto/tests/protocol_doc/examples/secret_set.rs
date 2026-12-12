use serde_json::{Value, json, to_value};
use shed_proto::SecretSet;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(SecretSet {
            name: "BOAT_API_KEY".into(),
            scope: None,
            value: "bk_0123456789abcdef".into(),
        })
        .unwrap(),
        json!({}),
    )
}
