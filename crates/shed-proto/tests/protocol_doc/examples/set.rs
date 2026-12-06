use serde_json::{Value, json, to_value};
use shed_proto::Applied;

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"name": "agent", "effort": "high", "confirm": true}),
        to_value(Applied::Restarted).unwrap(),
    )
}
