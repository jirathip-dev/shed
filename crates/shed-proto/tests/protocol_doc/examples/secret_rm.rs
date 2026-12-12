use serde_json::{Value, json, to_value};
use shed_proto::SecretName;

pub(crate) fn example() -> (Value, Value) {
    let name = SecretName {
        name: "BOAT_API_KEY".into(),
        scope: None,
    };
    (to_value(name).unwrap(), json!({}))
}
