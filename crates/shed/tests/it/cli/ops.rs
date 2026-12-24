use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::Command;

use serde_json::Value;
use shed_server::proto::VERSION;

use crate::common::{Process, Server, eventually, temp_dir};

fn is_rfc3339_utc(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.len() == 20 && s.ends_with('Z') && s.as_bytes().get(10) == Some(&b'T'))
}

#[test]
fn a_panic_appends_one_crash_record_to_default_crashes_jsonl() {
    let dir = temp_dir("ops-panic");
    let (reader, writer) = std::io::pipe().expect("pipe");
    drop(reader);
    let status = Command::new(crate::SHED)
        .arg("schema")
        .env("HOME", &dir)
        .env_remove("XDG_STATE_HOME")
        .stdout(writer)
        .stderr(std::process::Stdio::null())
        .status()
        .expect("shed runs");
    assert!(!status.success(), "printing to a closed pipe panics");
    let log = dir.join(".local/state/shed/crashes.jsonl");
    let text = fs::read_to_string(&log).expect("crashes.jsonl text");
    let records: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("crash JSONL record"))
        .collect();
    assert_eq!(records.len(), 1, "{text}");
    let r = &records[0];
    let keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["kind", "at", "version", "fingerprint", "title", "detail"]
    );
    assert_eq!(r["kind"], "panic");
    assert!(is_rfc3339_utc(&r["at"]), "{r}");
    assert_eq!(r["version"], VERSION);
    assert!(r["fingerprint"].as_str().unwrap().contains(".rs:"), "{r}");
    assert!(r["title"].as_str().unwrap().contains("Broken pipe"), "{r}");
    assert!(!r["detail"].as_str().unwrap().is_empty(), "{r}");
}

#[test]
fn a_panic_honors_xdg_state_home_for_crashes_jsonl() {
    let dir = temp_dir("ops-panic-xdg");
    let xdg = dir.join("xdg-state");
    let (reader, writer) = std::io::pipe().expect("pipe");
    drop(reader);
    let status = Command::new(crate::SHED)
        .arg("schema")
        .env("HOME", &dir)
        .env("XDG_STATE_HOME", &xdg)
        .stdout(writer)
        .stderr(std::process::Stdio::null())
        .status()
        .expect("shed runs");
    assert!(!status.success(), "printing to a closed pipe panics");
    let log = xdg.join("shed/crashes.jsonl");
    let text = fs::read_to_string(&log).expect("crashes.jsonl text under XDG_STATE_HOME");
    let record: Value = serde_json::from_str(text.trim_end()).expect("crash JSONL record");
    assert_eq!(record["kind"], "panic");
    assert_eq!(record["version"], VERSION);
    assert!(!dir.join(".local/state/shed/crashes.jsonl").exists());
}

#[test]
fn a_fatal_serve_error_appends_one_crash_record() {
    let dir = temp_dir("ops-fatal");
    fs::create_dir(dir.join("state.json")).expect("blocking directory at state.json");
    let out = crate::common::Shed::new(crate::SHED)
        .arg("--dir")
        .arg(&dir)
        .arg("serve")
        .output()
        .expect("shed serve runs");
    assert!(!out.status.success(), "corrupt state path fails serve");
    let log = dir.join("crashes.jsonl");
    let text = fs::read_to_string(&log).expect("crashes.jsonl text");
    let records: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("crash JSONL record"))
        .collect();
    assert_eq!(records.len(), 1, "{text}");
    let r = &records[0];
    assert_eq!(r["kind"], "fatal");
    assert!(is_rfc3339_utc(&r["at"]), "{r}");
    assert_eq!(r["version"], VERSION);
    assert!(
        r["fingerprint"].as_str().unwrap().starts_with("fatal:io:"),
        "{r}"
    );
    assert!(!r["title"].as_str().unwrap().is_empty(), "{r}");
    assert!(!r["detail"].as_str().unwrap().is_empty(), "{r}");
}

#[test]
fn already_running_does_not_append_a_crash_record() {
    let dir = temp_dir("ops-already-running");
    let _server = Server::start(&dir);
    let out = crate::common::Shed::new(crate::SHED)
        .arg("--dir")
        .arg(&dir)
        .arg("serve")
        .output()
        .expect("second shed serve runs");
    assert!(!out.status.success());
    assert!(!dir.join("crashes.jsonl").exists());
}

fn get(port: u16, path: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).ok()?;
    Some(reply)
}

#[test]
fn status_answers_the_heartbeat_on_loopback() {
    let dir = temp_dir("ops-status");
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("a free port")
        .port();
    let _server = Process::with_env(&dir, "3600", &[("SHED_STATUS_PORT", &port.to_string())]);
    let mut reply = String::new();
    eventually("/status", || {
        reply = get(port, "/status").unwrap_or_default();
        !reply.is_empty()
    });
    let (head, body) = reply.split_once("\r\n\r\n").expect("an HTTP reply");
    assert!(head.starts_with("HTTP/1.1 200 "), "{reply}");
    let beat: Value = serde_json::from_str(body).expect("heartbeat JSON");
    let keys: Vec<&str> = beat
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["service", "version", "started_at", "crashed"]);
    assert_eq!(beat["service"], "shed");
    assert_eq!(beat["version"], VERSION);
    assert!(is_rfc3339_utc(&beat["started_at"]), "{beat}");
    assert_eq!(beat["crashed"], false);
    let again: Value = serde_json::from_str(
        get(port, "/status")
            .unwrap()
            .split_once("\r\n\r\n")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(again["started_at"], beat["started_at"]);
    assert_eq!(again["crashed"], false);
    assert!(get(port, "/other").unwrap().starts_with("HTTP/1.1 404 "));
}
