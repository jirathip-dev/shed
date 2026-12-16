use std::collections::BTreeMap;

use serde_json::{Value, json, to_value};
use shed_proto::{Slots, Ticket};

pub(crate) fn example() -> (Value, Value) {
    let ticket = |holder: &str, cmd: &str, since, running| Ticket {
        kind: "build".into(),
        holder: holder.into(),
        cmd: cmd.into(),
        since,
        running,
    };
    (
        json!({"machine": "box"}),
        to_value(Slots {
            max: 3,
            kinds: BTreeMap::from([("build".into(), 1)]),
            line: vec![
                ticket("lane-a", "cargo test", 1_762_416_000, true),
                ticket("lane-b", "cargo build", 1_762_416_030, false),
            ],
        })
        .unwrap(),
    )
}
