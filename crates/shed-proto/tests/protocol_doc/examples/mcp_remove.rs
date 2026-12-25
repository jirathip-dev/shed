use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (json!({"name": "supabase"}), json!({}))
}
