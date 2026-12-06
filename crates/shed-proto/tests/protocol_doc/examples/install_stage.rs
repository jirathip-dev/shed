use serde_json::{Value, json};

use crate::machine::{DROVER, install, source};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"source": source(), "build": "1a2b3c4", "dest": DROVER}),
        install(Some("drover 0.4.0 (1a2b3c4)")),
    )
}
