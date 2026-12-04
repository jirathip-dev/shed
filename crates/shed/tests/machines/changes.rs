use std::io::BufRead as _;
use std::time::Duration;

use serde_json::{Value, json};
use shed_server::proto::{Method, Target};

use crate::common::{Server, temp_dir};
use crate::fake_hosts;

#[test]
fn changes_stream_a_link_added_up_down_and_removed_by_machine_name() {
    let root = temp_dir("changes-link");
    let bin = fake_hosts(&root);
    let remote = Server::start(&root.join("remote"));
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let local = root.join("local");
    let _local = Server::with_env(&local, "3600", &[("PATH", &path)]);
    let socket = shed_server::Paths::in_dir(&local).socket;
    let mut live = shed_client::Conn::connect(&socket).expect("connect");
    let _: Value = live.call(Method::Changes, &json!({})).expect("changes");
    let (reader, _writer) = live.split();
    let timeout = Some(Duration::from_secs(20));
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    let mut changes = reader
        .lines()
        .map(|l| serde_json::from_str::<Value>(&l.expect("a change line")).expect("JSON"));
    let mut calls = shed_client::Conn::connect(&socket).expect("connect");
    let add = json!({"name": "box", "target": "user@box.example"});
    let _: Value = calls.call(Method::MachineAdd, &add).expect("machine.add");

    let added = json!({"kind": "link_added", "machine": "box", "state": "down"});
    assert_eq!(changes.next(), Some(added));
    let up = json!({"kind": "link_state", "machine": "box", "state": "up"});
    assert_eq!(changes.next(), Some(up));
    drop(remote);
    let cut = changes.next().expect("the cut");
    assert_eq!(
        (&cut["kind"], &cut["machine"]),
        (&json!("link_state"), &json!("box"))
    );
    assert_ne!(cut["state"], "up", "{cut}");
    let rm = Target { name: "box".into() };
    let _: Value = calls.call(Method::MachineRm, &rm).expect("machine.rm");
    let removed = json!({"kind": "link_removed", "machine": "box"});
    let rest: Vec<Value> = changes.by_ref().take_while(|c| *c != removed).collect();
    assert!(rest.iter().all(|c| c["kind"] == "link_state"), "{rest:?}");
}
