use std::path::PathBuf;

use serde_json::{Value, json, to_value};
use shed_proto::FileParams;

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(FileParams {
            path: PathBuf::from("/home/user/project/VERSION"),
            data: Some(b"1.3.0\n".to_vec()),
            lines: None,
            mode: Some(0o600),
            machine: None,
        })
        .unwrap(),
        json!({}),
    )
}
