use std::path::PathBuf;

use serde_json::{Value, to_value};
use shed_proto::{Kind, Lang, OutlineParams, OutlineResult};

use crate::code::symbol;

pub(crate) fn example() -> (Value, Value) {
    let params = OutlineParams {
        path: PathBuf::from("/home/user/project/src/job.rs"),
        machine: Some("box".into()),
    };
    let result = OutlineResult {
        path: "/home/user/project/src/job.rs".into(),
        lang: Lang::Rust,
        lines: 49,
        symbols: vec![
            symbol(Kind::Struct, "Job", 9, 14, 0),
            symbol(Kind::Impl, "Job", 37, 49, 0),
            symbol(Kind::Fn, "run", 38, 44, 1),
        ],
    };
    (to_value(params).unwrap(), to_value(result).unwrap())
}
