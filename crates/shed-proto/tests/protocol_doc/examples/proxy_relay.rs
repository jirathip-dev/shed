use serde_json::{Value, json, to_value};
use shed_proto::Relay;

pub(crate) fn example() -> (Value, Value) {
    (
        json!({}),
        to_value(Relay {
            port: 41_234,
            socket: "/run/user/1000/up-5e0c9a1f.sock".into(),
        })
        .unwrap(),
    )
}
