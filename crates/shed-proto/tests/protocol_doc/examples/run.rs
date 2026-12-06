use serde_json::Value;

pub(crate) fn example() -> (Value, Value) {
    (crate::terminal::run_params(), crate::terminal::running())
}
