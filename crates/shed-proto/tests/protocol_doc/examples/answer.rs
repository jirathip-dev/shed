use serde_json::{Value, json, to_value};
use shed_proto::{AnswerAction, AnswerParams};

pub(crate) fn example() -> (Value, Value) {
    let content = json!({"color": "blue", "color_note": "a dark one"});
    (
        to_value(AnswerParams {
            name: "agent".into(),
            request: Some("q1".into()),
            action: AnswerAction::Accept,
            content: content.as_object().cloned().unwrap_or_default(),
        })
        .unwrap(),
        json!({}),
    )
}
