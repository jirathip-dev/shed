use serde_json::{Value, to_value};
use shed_proto::flow::Life;
use shed_proto::{Reported, TerminalInfo, WaitOutcome, WaitParams, WaitResult};

pub(crate) fn example() -> (Value, Value) {
    (
        to_value(WaitParams {
            name: "build".into(),
            children: None,
            until: vec!["done".into(), "blocked".into()],
            kind: Some("question".into()),
            output: Some("^ok \\d+ tests$".into()),
            timeout: Some(600.0),
        })
        .unwrap(),
        to_value(WaitResult {
            outcome: WaitOutcome::Matched,
            terminal: asking(),
        })
        .unwrap(),
    )
}

fn asking() -> TerminalInfo {
    TerminalInfo {
        reported: Some(Reported {
            state: "blocked".into(),
            kind: Some("question".into()),
            progress: Some(40),
            app: Some("make".into()),
            title: Some("Docs".into()),
            msg: Some("Overwrite config.toml?".into()),
            ..Reported::default()
        }),
        records: vec![Reported {
            state: "working".into(),
            id: Some("build/tests".into()),
            ..Reported::default()
        }],
        ..crate::terminal::info(Life::Running)
    }
}
