use serde_json::{Value, json, to_value};
use shed_proto::Proc;

use crate::machine::proc;

pub(crate) fn example() -> (Value, Value) {
    let agent = Proc {
        depth: 0,
        ppid: 1,
        pid: 4200,
        cpu_pct: 3,
        cpu_ms: 18_000,
        rss_mb: 180,
        command: "node agent.js".into(),
        own: true,
        ..proc(4200, None)
    };
    let procs = vec![agent, proc(4242, None)];
    (json!({"name": "lane-1"}), to_value(procs).unwrap())
}
