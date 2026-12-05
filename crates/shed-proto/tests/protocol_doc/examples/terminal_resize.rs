use serde_json::{Value, json, to_value};
use shed_proto::TerminalResizeParams;

pub(crate) fn example() -> (Value, Value) {
    let params = TerminalResizeParams {
        terminal: None,
        cols: 60,
        rows: 30,
    };
    (to_value(params).unwrap(), json!({}))
}
