use serde_json::{Value, json, to_value};
use shed_proto::TerminalParams;

pub(crate) fn example() -> (Value, Value) {
    let params = TerminalParams {
        terminal: "agent".into(),
    };
    (to_value(params).unwrap(), json!({}))
}
