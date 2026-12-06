use serde_json::{Value, to_value};
use shed_proto::AccountSet;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(AccountSet {
            provider: "claude".into(),
            name: "work".into(),
            ends: Some("2027-01-01".into()),
            machine: None,
        })
        .unwrap(),
        to_value(crate::accounts::work()).unwrap(),
    )
}
