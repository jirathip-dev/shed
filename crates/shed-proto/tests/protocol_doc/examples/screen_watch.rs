use serde_json::{Value, json, to_value};
use shed_proto::WatchParams;

pub(crate) fn example() -> (Value, Value) {
    let params = WatchParams {
        terminal: "build".into(),
        since: Some(41),
    };
    (to_value(params).unwrap(), json!({}))
}
