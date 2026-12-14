use serde_json::{Value, json, to_value};
use shed_proto::ProxyKey;
use shed_proto::flow::{Flow, key::State};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({}),
        to_value(vec![ProxyKey {
            id: "3f9a1c2e".into(),
            terminal: "box/lane-256-impl".into(),
            provider: "claude".into(),
            account: "work".into(),
            created: 1_762_416_000,
            run: "lane-256-impl-1".into(),
            flow: Some(Flow {
                state: State::InUse,
                since: 1_762_416_002,
                row: "K1".into(),
                stuck: None,
            }),
        }])
        .unwrap(),
    )
}
