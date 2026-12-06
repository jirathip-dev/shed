use serde_json::{Value, json, to_value};
use shed_proto::SendParams;

pub(crate) fn example() -> (Value, Value) {
    let params = SendParams {
        name: "build".into(),
        text: "make lint".into(),
        attachments: vec!["1-lint.log".into()],
        ..SendParams::default()
    };
    (to_value(params).unwrap(), json!({}))
}
