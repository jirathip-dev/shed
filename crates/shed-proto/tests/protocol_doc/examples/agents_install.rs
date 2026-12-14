use std::collections::BTreeMap;

use serde_json::{Value, json, to_value};
use shed_proto::TerminalInfo;
use shed_proto::flow::Life;

pub(crate) fn example() -> (Value, Value) {
    (json!({"id": "claude-acp"}), agents_install())
}

fn agents_install() -> Value {
    let cmd = [
        "/usr/local/bin/shed",
        "agents",
        "add",
        "claude-acp",
        "--update",
    ];
    to_value(TerminalInfo {
        name: "agents-install-claude-acp".into(),
        labels: BTreeMap::new(),
        cmd: cmd.map(Into::into).into(),
        keep: false,
        parent: None,
        source: Some("shed-desktop".into()),
        ..crate::terminal::info(Life::Running)
    })
    .unwrap()
}
