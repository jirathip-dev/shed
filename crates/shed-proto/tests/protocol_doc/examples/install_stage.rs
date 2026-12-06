use serde_json::{Value, json};

use crate::machine::{ORCH, install, source};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"source": source(), "build": "1a2b3c4", "dest": ORCH}),
        install(Some("orch 0.4.0 (1a2b3c4)")),
    )
}
