use serde_json::{Value, to_value};

pub(crate) fn example() -> (Value, Value) {
    (
        crate::accounts::named(),
        to_value(crate::accounts::work()).unwrap(),
    )
}
