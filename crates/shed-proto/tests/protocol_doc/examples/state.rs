use serde_json::{Value, to_value};
use shed_proto::{State, StateParams, TerminalInfo};

use crate::terminal::{done, info};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(StateParams {
            name: "build".into(),
            report: done(),
        })
        .unwrap(),
        to_value(TerminalInfo {
            reported: Some(done()),
            ..info(State::Running)
        })
        .unwrap(),
    )
}
