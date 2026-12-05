use std::collections::BTreeMap;

use serde_json::{Value, json, to_value};
use shed_proto::LsParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(LsParams {
            labels: BTreeMap::from([("issue".into(), "7".into())]),
            parent: Some("lead".into()),
        })
        .unwrap(),
        json!([crate::terminal::running()]),
    )
}
