use std::collections::BTreeMap;

use serde_json::{Value, to_value};
use shed_proto::flow::{Class, Differs, FlowName, FlowReport, Mode};
use shed_proto::{Report, ReportParams};

pub(crate) fn example() -> (Value, Value) {
    let terminal = FlowReport {
        flow: FlowName::Terminal,
        mode: Mode::Shadow,
        subjects: 4,
        fired: BTreeMap::from([("T1".into(), 4), ("T4".into(), 4), ("T9".into(), 1)]),
        never_seen: vec!["replace".into(), "expired".into()],
        unexpected: BTreeMap::new(),
        stuck: BTreeMap::from([("tree-left".into(), 1)]),
        disagreements: vec![Class {
            kind: Differs::Action,
            row: "T9".into(),
            table: "end-tree".into(),
            code: "exited".into(),
            count: 1,
            first: 1_762_416_000,
            last: 1_762_416_000,
            sample: "build".into(),
        }],
    };
    let params = ReportParams {
        since: Some(1_762_000_000),
        machine: None,
    };
    let report = Report {
        build: "4254d78".into(),
        since: 1_762_000_000,
        flows: vec![terminal],
    };
    (to_value(params).unwrap(), to_value(report).unwrap())
}
