use serde_json::{Value, json, to_value};
use shed_proto::AccountAnswer;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(AccountAnswer {
            provider: "claude".into(),
            name: "work".into(),
            answer: "the-code-the-page-shows".into(),
            machine: None,
        })
        .unwrap(),
        json!({}),
    )
}
