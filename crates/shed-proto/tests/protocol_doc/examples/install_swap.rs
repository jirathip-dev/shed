use serde_json::{Value, json};

use crate::machine::{DROVER, install};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"dest": DROVER, "build": "1a2b3c4"}),
        install(None),
    )
}
