use serde_json::{Value, json, to_value};
use shed_proto::Matched;

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"id": "fake-acp", "text": "working…\nfake: limit hit, back at 3pm."}),
        to_value(Matched {
            limit: Some("fake: limit hit, back at 3pm.".into()),
            resets: Some("3pm".into()),
            auth: None,
        })
        .unwrap(),
    )
}
