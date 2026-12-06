use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (crate::accounts::named(), json!({}))
}
