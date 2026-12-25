use serde_json::{Value, json, to_value};
use shed_proto::MachineParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(MachineParams {
            name: "box".into(),
            target: "user@box.example".into(),
            ssh_config: Some("/home/user/box/ssh_config".into()),
        })
        .unwrap(),
        json!({}),
    )
}
