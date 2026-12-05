use serde_json::{Value, json};

use crate::machine::{DROVER, install};

pub(crate) fn example() -> (Value, Value) {
    (json!({"dest": DROVER}), install(None))
}
