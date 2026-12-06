use serde_json::{Value, to_value};
use shed_proto::{AccountMoves, AccountUse, Stayed};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(AccountUse {
            provider: "claude".into(),
            name: Some("work".into()),
            machine: None,
        })
        .unwrap(),
        to_value(AccountMoves {
            moved: vec!["lane-1".into()],
            stayed: vec![Stayed {
                terminal: "lane-2".into(),
                why: "on named account home".into(),
            }],
        })
        .unwrap(),
    )
}
