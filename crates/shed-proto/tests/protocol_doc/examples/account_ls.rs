use serde_json::{Value, json, to_value};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"provider": "claude", "machine": "box"}),
        to_value(vec![crate::accounts::work()]).unwrap(),
    )
}
