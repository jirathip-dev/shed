use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::Command;

use serde_json::Value;
use shed_server::proto::VERSION;

use crate::SHED;
use crate::common::{Server, eventually, temp_dir};

fn is_rfc3339_utc(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.len() == 20 && s.ends_with('Z') && s.as_bytes().get(10) == Some(&b'T'))
}

#[test]
fn a_panic_appends_one_beacon_record_to_the_log() {
    let dir = temp_dir("signals-panic");
    let log = dir.join("shed.log");
    let (reader, writer) = std::io::pipe().expect("pipe");
    drop(reader);
    let status = Command::new(SHED)
        .arg("schema")
        .stdout(writer)
        .stderr(std::fs::File::create(&log).expect("log"))
        .status()
        .expect("shed runs");
    assert!(!status.success(), "printing to a closed pipe panics");
    let text = std::fs::read_to_string(&log).expect("log text");
    let records: Vec<Value> = text
        .lines()
        .filter(|l| l.starts_with("{\"beacon\":"))
        .map(|l| serde_json::from_str(l).expect("record JSON"))
        .collect();
    assert_eq!(records.len(), 1, "{text}");
    let r = &records[0];
    let keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys[0], "beacon", "{r}");
    assert_eq!(r["beacon"], 1);
    assert_eq!(r["kind"], "panic");
    assert_eq!(r["service"], "shed");
    assert!(is_rfc3339_utc(&r["at"]), "{r}");
    assert!(
        r["message"].as_str().unwrap().contains("Broken pipe"),
        "{r}"
    );
    assert!(r["fingerprint"].as_str().unwrap().contains(".rs:"), "{r}");
    assert!(!r["detail"].as_str().unwrap().is_empty(), "{r}");
    assert!(r["pid"].as_i64().is_some_and(|p| p > 0), "{r}");
    assert_eq!(r["version"], VERSION);
}

fn get(port: u16, path: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).ok()?;
    Some(reply)
}

#[test]
fn status_answers_the_beacon_heartbeat_on_loopback() {
    let dir = temp_dir("signals-status");
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("a free port")
        .port();
    let _server = Server::with_env(&dir, "3600", &[("SHED_STATUS_PORT", &port.to_string())]);
    let mut reply = String::new();
    eventually("/status", || {
        reply = get(port, "/status").unwrap_or_default();
        !reply.is_empty()
    });
    let (head, body) = reply.split_once("\r\n\r\n").expect("an HTTP reply");
    assert!(head.starts_with("HTTP/1.1 200 "), "{reply}");
    let beat: Value = serde_json::from_str(body).expect("heartbeat JSON");
    assert_eq!(beat["beacon"], 1);
    assert_eq!(beat["service"], "shed");
    assert_eq!(beat["version"], VERSION);
    assert!(is_rfc3339_utc(&beat["started_at"]), "{beat}");
    assert_eq!(beat["status"], "ok");
    assert_eq!(beat["message"], "");
    let again: Value = serde_json::from_str(
        get(port, "/status")
            .unwrap()
            .split_once("\r\n\r\n")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(again["started_at"], beat["started_at"]);
    assert!(get(port, "/other").unwrap().starts_with("HTTP/1.1 404 "));
}
