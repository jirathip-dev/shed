use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"terminal": "build", "text": "make lint"}),
        json!({}),
    )
}
