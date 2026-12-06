use serde_json::{Value, json};

use crate::machine::{ORCH, install};

pub(crate) fn example() -> (Value, Value) {
    (json!({"dest": ORCH}), install(None))
}
