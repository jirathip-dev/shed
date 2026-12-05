use serde_json::{Value, json, to_value};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"agent": "claude-acp", "labels": {"issue": "7"}}),
        to_value(vec![crate::acp::session_record()]).unwrap(),
    )
}
