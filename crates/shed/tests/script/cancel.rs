use std::io::{BufRead as _, BufReader};
use std::time::Duration;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::clock;
use shed_server::proto::Method;

use super::{alive, error_code, guard, lines, raw, script, start};
use crate::common::{Server, eventually, temp_dir};

#[test]
fn a_hung_wait_stops_at_the_deadline() {
    let dir = temp_dir("script-deadline");
    let _server = Server::start(&dir);
    start(&dir, "t");
    let wait = "await shed.wait({ name: 't', until: ['done'] }); return 1;";
    let reply = script(&dir, &json!({ "code": wait, "timeout": 1 }));
    assert_eq!(error_code(&reply), "DEADLINE");
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .ends_with("in flight: wait"),
        "{reply}"
    );
    let over = Conn::connect(&Paths::in_dir(&dir).socket)
        .unwrap()
        .call::<_, Value>(
            Method::Script,
            &json!({ "code": "return 1", "timeout": 601 }),
        );
    assert!(over.unwrap_err().to_string().contains("INVALID_PARAMS"));
}

#[test]
fn closing_the_connection_cancels_the_calls_in_flight() {
    let dir = temp_dir("script-cancel");
    let _server = Server::start(&dir);
    guard(&dir, "allow", "run");
    let (pid, marker) = (dir.join("pid"), dir.join("marker"));
    let sh = format!("sleep 30 & echo $! > {pid:?}; wait; touch {marker:?}");
    let code = format!("await shed.exec({{ cmd: ['sh', '-c', {sh:?}] }}); return 1;");
    let stream = raw(&dir, &json!({ "code": code }));
    eventually("the exec to start", || lines(&dir, "pid").len() == 1);
    let sleeping = lines(&dir, "pid").remove(0);
    drop(stream);
    eventually("the exec's group to end", || !alive(&sleeping));
    clock::sleep(Duration::from_millis(300));
    assert!(!marker.exists());
}

#[test]
fn a_peer_that_only_stops_writing_gets_its_reply() {
    let dir = temp_dir("script-halfclose");
    let _server = Server::start(&dir);
    start(&dir, "t");
    let wait = "await shed.wait({ name: 't', until: ['done'], timeout: 1.5 }); return 'replied';";
    let stream = raw(&dir, &json!({ "code": wait }));
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let replies: Vec<Value> = BufReader::new(stream)
        .lines()
        .map(|l| serde_json::from_str(&l.unwrap()).unwrap())
        .collect();
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(replies[1]["result"]["result"], "replied");
}
