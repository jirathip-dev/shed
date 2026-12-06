use serde_json::Value;

pub(crate) fn example() -> (Value, Value) {
    (crate::terminal::target(), crate::terminal::running())
}
