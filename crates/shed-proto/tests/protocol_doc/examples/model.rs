use serde_json::{Value, json, to_value};
use shed_proto::ModelParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(ModelParams {
            name: "agent".into(),
            model: "haiku".into(),
        })
        .unwrap(),
        json!({}),
    )
}
