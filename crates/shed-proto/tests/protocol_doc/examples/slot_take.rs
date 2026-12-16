use serde_json::{Value, to_value};
use shed_proto::{Slot, Taken};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(Slot {
            kind: "build".into(),
            holder: "shed-impl-785".into(),
            cmd: "cargo test".into(),
            wait_s: 1800,
        })
        .unwrap(),
        to_value(Taken {
            admitted: true,
            waited_s: 42,
        })
        .unwrap(),
    )
}
