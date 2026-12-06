use std::path::PathBuf;

use serde_json::{Value, to_value};
use shed_proto::HandoverCheckParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(HandoverCheckParams {
            build: "1a2b3c4".into(),
            candidate: PathBuf::from("/home/user/.cargo/bin/shed.new"),
        })
        .unwrap(),
        crate::machine::handover(),
    )
}
