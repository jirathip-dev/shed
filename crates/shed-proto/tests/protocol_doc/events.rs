use shed_proto::{EventKind, Phase, TunnelBreak, TunnelState, flow::FlowName};

use crate::terminal::{RESOURCES, done};

pub(crate) fn terminal_events() -> Vec<EventKind> {
    vec![
        EventKind::Started,
        EventKind::State(Box::new(done())),
        EventKind::Resources(RESOURCES),
        EventKind::MemLimit {
            limit_mb: 4096,
            process: "cc1plus".into(),
            rss_mb: 4301,
            ended_by: "shed".into(),
        },
        EventKind::Exited { code: Some(0) },
        EventKind::Killed,
        EventKind::Flow {
            flow: FlowName::Terminal,
            id: "lane-7".into(),
            from: "running".into(),
            to: "exited".into(),
            fact: "exit".into(),
            row: "T9".into(),
        },
        EventKind::Stuck {
            flow: FlowName::Terminal,
            id: "lane-7".into(),
            state: "exited".into(),
            row: "T9".into(),
            why: "tree-left".into(),
            tries: 3,
        },
        EventKind::Phase {
            phase: Phase::FirstToken,
            at_ms: 1_763_337_601_800,
        },
        EventKind::Tunnel {
            state: TunnelState::Broken,
            why: Some(TunnelBreak::Silent),
            at_ms: 1_763_337_641_200,
        },
    ]
}
