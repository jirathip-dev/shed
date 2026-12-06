use serde_json::{Value, json};

use crate::machine::{ORCH, install};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"dest": ORCH, "build": "1a2b3c4"}),
        install(None),
    )
}
