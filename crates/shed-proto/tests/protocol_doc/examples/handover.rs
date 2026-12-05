use serde_json::{Value, to_value};
use shed_proto::HandoverParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(HandoverParams {
            build: "1a2b3c4".into(),
        })
        .unwrap(),
        crate::machine::handover(),
    )
}
