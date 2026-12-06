use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (crate::acp::emit_params(), json!({}))
}
