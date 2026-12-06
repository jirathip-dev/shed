use std::collections::BTreeMap;

use serde_json::{Value, json, to_value};
use shed_proto::EventsParams;

pub(crate) fn example() -> (Value, Value) {
    let params = EventsParams {
        labels: BTreeMap::from([("issue".into(), "7".into())]),
        since: Some(120),
    };
    (to_value(params).unwrap(), json!({}))
}
