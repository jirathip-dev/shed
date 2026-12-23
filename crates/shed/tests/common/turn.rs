use std::io::BufRead as _;
use std::path::Path;

use serde_json::Value;
use shed_client::Conn;
use shed_server::proto::{EventsParams, Method};
use shed_server::{Paths, clock};

pub fn done_after(dir: &Path, name: &str, act: impl FnOnce()) {
    let mut client = Conn::connect(&Paths::in_dir(dir).socket).expect("connect");
    let _: Value = client
        .call(Method::Events, &EventsParams::default())
        .expect("events");
    let (reader, _writer) = client.split();
    let timeout = Some(clock::PATIENCE);
    reader.get_ref().set_read_timeout(timeout).expect("timeout");
    act();
    let ended = reader.lines().find_map(|line| {
        let e: Value = serde_json::from_str(&line.expect("an event line")).expect("event JSON");
        let ended = e["event"] == "state" && (e["state"] == "done" || e["state"] == "error");
        (ended && e["name"] == name).then(|| e["state"].clone())
    });
    assert_eq!(ended, Some("done".into()), "{name}'s turn");
}
