use std::path::PathBuf;

use serde_json::{Value, json, to_value};
use shed_proto::flow::{Flow, Link, Machine};
use shed_proto::{Hello, LinkInfo, MachineInfo};

pub(crate) fn example() -> (Value, Value) {
    fn flow<S>(state: S, row: &str) -> Flow<S> {
        Flow {
            state,
            since: 1_762_416_000,
            row: row.to_owned(),
            stuck: None,
        }
    }
    let up = MachineInfo {
        name: "box".into(),
        target: "user@box.example".into(),
        ssh_config: Some("/home/user/box/ssh_config".into()),
        flow: flow(Machine::Up, "M4"),
        by: Some("drover".into()),
        link: Some(LinkInfo {
            flow: flow(Link::Up, "L1"),
            last_up: None,
            error: None,
            hello: Some(Hello {
                build: "4254d78".into(),
                ..Hello::ours()
            }),
            os: Some("linux".into()),
            arch: Some("x86_64".into()),
            home: Some(PathBuf::from("/home/user")),
            proxy: Some(41_234),
        }),
    };
    let removed = MachineInfo {
        name: "old".into(),
        target: "user@old.example".into(),
        ssh_config: None,
        flow: flow(Machine::Removed, "M9"),
        by: Some("file".into()),
        link: None,
    };
    (json!({}), to_value([up, removed]).unwrap())
}
