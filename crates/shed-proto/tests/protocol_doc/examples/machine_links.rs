use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json, to_value};
use shed_proto::flow::Flow;
use shed_proto::{Hello, Link, LinkState};

pub(crate) fn example() -> (Value, Value) {
    let link = |state, error: Option<&str>| Link {
        state,
        since: 1_762_416_000,
        flow: Some(Flow {
            state: match state {
                LinkState::Up => shed_proto::flow::Link::Up,
                _ => shed_proto::flow::Link::Down,
            },
            since: 1_762_416_000,
            row: if error.is_some() { "L2" } else { "L1" }.to_owned(),
            stuck: None,
        }),
        error: error.map(str::to_owned),
        down_since: error.map(|_| 1_762_415_000),
        hello: None,
        os: None,
        arch: None,
        home: None,
        proxy: None,
    };
    let up = Link {
        hello: Some(Hello {
            build: "4254d78".into(),
            ..Hello::ours()
        }),
        os: Some("linux".into()),
        arch: Some("x86_64".into()),
        home: Some(PathBuf::from("/home/user")),
        proxy: Some(41_234),
        ..link(LinkState::Up, None)
    };
    let refused = "SHED_VERSION: shed 0.1.0 here, 0.2.0 on old; install the same version on both";
    let links = BTreeMap::from([("box", up), ("old", link(LinkState::Down, Some(refused)))]);
    (json!({}), to_value(links).unwrap())
}
