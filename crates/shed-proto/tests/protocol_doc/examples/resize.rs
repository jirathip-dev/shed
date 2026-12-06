use serde_json::{Value, json, to_value};
use shed_proto::ResizeParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(ResizeParams {
            name: "build".into(),
            rows: 50,
            cols: 120,
        })
        .unwrap(),
        json!({}),
    )
}
