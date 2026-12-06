use shed_proto::{EventKind, Phase};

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
        EventKind::Phase {
            phase: Phase::FirstToken,
            at_ms: 1_763_337_601_800,
        },
    ]
}
