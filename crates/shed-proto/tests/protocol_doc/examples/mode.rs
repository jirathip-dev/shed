use serde_json::{Value, json, to_value};
use shed_proto::ModeParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(ModeParams {
            name: "agent".into(),
            mode: "plan".into(),
        })
        .unwrap(),
        json!({}),
    )
}
