use std::path::PathBuf;

use serde_json::{Value, json, to_value};
use shed_proto::{FileParams, Span};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(FileParams {
            path: PathBuf::from("/home/user/project/CHANGELOG.md"),
            data: None,
            lines: Some(Span { start: 3, end: 3 }),
            mode: None,
            machine: None,
        })
        .unwrap(),
        json!(b"## 1.2.0\n"),
    )
}
