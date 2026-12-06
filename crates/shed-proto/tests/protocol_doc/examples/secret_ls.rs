use serde_json::{Value, json, to_value};
use shed_proto::SavedSecret;

pub(crate) fn example() -> (Value, Value) {
    (
        json!({}),
        to_value(vec![SavedSecret {
            name: "BOAT_API_KEY".into(),
            saved_at: Some(1_762_416_000),
        }])
        .unwrap(),
    )
}
