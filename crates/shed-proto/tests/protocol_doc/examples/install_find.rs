use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        crate::machine::source(),
        json!({"tag": "build-1a2b3c4", "assets": {"drover-aarch64-apple-darwin": "9f86d081884c7d65"}}),
    )
}
