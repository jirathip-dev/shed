use serde_json::{Value, json, to_value};
use shed_proto::KeyId;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(KeyId {
            id: "3f9a1c2e".into(),
        })
        .unwrap(),
        json!({}),
    )
}
