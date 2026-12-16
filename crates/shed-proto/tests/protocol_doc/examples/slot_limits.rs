use std::collections::BTreeMap;

use serde_json::{Value, json, to_value};
use shed_proto::SlotLimits;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(SlotLimits {
            machine: Some("box".into()),
            max: 3,
            kinds: BTreeMap::from([("build".into(), 1)]),
        })
        .unwrap(),
        json!({}),
    )
}
