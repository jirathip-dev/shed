use serde_json::{Value, to_value};
use shed_proto::{MachineStats, StatsParams};

use crate::machine::{proc, sample};

pub(crate) fn example() -> (Value, Value) {
    let since = Some(1_762_416_000);
    let stats = MachineStats {
        now: sample(1_762_416_090),
        history: vec![sample(1_762_416_060)],
        top_cpu: vec![proc(4242, Some("box/lane-1"))],
        top_mem: vec![proc(4242, Some("box/lane-1"))],
    };
    let params = StatsParams {
        since,
        top: Some(1),
        machine: None,
    };
    (to_value(params).unwrap(), to_value(stats).unwrap())
}
