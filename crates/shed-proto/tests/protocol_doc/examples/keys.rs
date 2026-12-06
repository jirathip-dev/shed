use serde_json::{Value, json, to_value};
use shed_proto::KeysParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(KeysParams {
            name: "build".into(),
            keys: vec!["ctrl+c".into(), "enter".into()],
        })
        .unwrap(),
        json!({}),
    )
}
