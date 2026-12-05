use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"terminal": "build", "keys": ["esc", "ctrl-c", "up", "enter"]}),
        json!({}),
    )
}
