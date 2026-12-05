use std::path::PathBuf;

use serde_json::{Value, to_value};
use shed_proto::{FindParams, FindResult, Found, Kind, Lang};

use crate::code::symbol;

pub(crate) fn example() -> (Value, Value) {
    let params = FindParams {
        root: PathBuf::from("/home/user/project"),
        query: "job retries".into(),
        top: Some(2),
        ..FindParams::default()
    };
    let result = FindResult {
        files: vec![Found {
            path: "src/job.rs".into(),
            lang: Lang::Rust,
            lines: 49,
            score: 136,
            why: vec!["name is job".into(), "lines: job 9, retries 4".into()],
            symbols: vec![
                symbol(Kind::Struct, "Job", 9, 14, 0),
                symbol(Kind::Impl, "Job", 37, 49, 0),
            ],
        }],
        total: 1,
        searched: 12,
    };
    (to_value(params).unwrap(), to_value(result).unwrap())
}
