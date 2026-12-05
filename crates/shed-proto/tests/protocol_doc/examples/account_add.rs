use serde_json::{Value, to_value};
use shed_proto::AccountAdd;

pub(crate) fn example() -> (Value, Value) {
    let params = AccountAdd {
        provider: "claude".into(),
        name: "work".into(),
        folder: None,
        token_file: Some("/home/user/claude-work.token".into()),
        machine: None,
    };
    (
        to_value(params).unwrap(),
        to_value(crate::accounts::work()).unwrap(),
    )
}
