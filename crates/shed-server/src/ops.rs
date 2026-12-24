use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::TcpListener;

use crate::Error;
use crate::clock::unix_now;
use crate::config;
use crate::proto::VERSION;

const SERVICE: &str = "shed";
const MAX_RECORD: usize = 8192;

static CRASHED: AtomicBool = AtomicBool::new(false);
static CRASH_LOG: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct CrashRecord {
    kind: &'static str,
    at: String,
    version: &'static str,
    fingerprint: String,
    title: String,
    detail: String,
}

#[derive(Serialize)]
struct Heartbeat {
    service: &'static str,
    version: &'static str,
    started_at: String,
    crashed: bool,
}

/// Directs crash records to `path` instead of the default `~/.local/state/shed/crashes.jsonl`.
pub fn set_crash_log(path: PathBuf) {
    *crate::lock(&CRASH_LOG) = Some(path);
}

/// Appends one crash JSONL record for each panic, marks the daemon crashed, then runs the default hook.
pub fn record_panics() {
    let default = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        CRASHED.store(true, Ordering::Release);
        if let Some(path) = crash_log_path() {
            append_record(&path, panic_record(info));
        }
        default(info);
    }));
}

pub(crate) fn record_fatal(err: &Error) {
    if matches!(err, Error::AlreadyRunning(_)) {
        return;
    }
    CRASHED.store(true, Ordering::Release);
    if let Some(path) = crash_log_path() {
        append_record(&path, fatal_record(err));
    }
}

fn crash_log_path() -> Option<PathBuf> {
    if let Some(path) = crate::lock(&CRASH_LOG).clone() {
        return Some(path);
    }
    default_crash_log()
}

fn default_crash_log() -> Option<PathBuf> {
    if let Some(state) = config::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(state).join("shed/crashes.jsonl"));
    }
    config::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".local/state/shed/crashes.jsonl"))
}

fn panic_record(info: &PanicHookInfo<'_>) -> CrashRecord {
    let message = info.payload_as_str().unwrap_or("panic");
    let first = message.lines().next().unwrap_or_default();
    let title = if first.is_empty() { "panic" } else { first };
    let fingerprint = info.location().map_or_else(
        || "panic:unknown".to_owned(),
        |loc| cut(&format!("panic:{}:{}", loc.file(), loc.line()), 128),
    );
    CrashRecord {
        kind: "panic",
        at: rfc3339(unix_now()),
        version: VERSION,
        fingerprint,
        title: cut(title, 500),
        detail: cut(&Backtrace::force_capture().to_string(), 4000),
    }
}

fn fatal_record(err: &Error) -> CrashRecord {
    let full = err.to_string();
    let first = full.lines().next().unwrap_or_default();
    let title = if first.is_empty() {
        "fatal error"
    } else {
        first
    };
    CrashRecord {
        kind: "fatal",
        at: rfc3339(unix_now()),
        version: VERSION,
        fingerprint: cut(&fatal_fingerprint(err), 128),
        title: cut(title, 500),
        detail: cut(&full, 4000),
    }
}

fn fatal_fingerprint(err: &Error) -> String {
    match err {
        Error::NoHome => "fatal:no_home".to_owned(),
        Error::NoRuntimeDir => "fatal:no_runtime_dir".to_owned(),
        Error::AlreadyRunning(_) => "fatal:already_running".to_owned(),
        Error::Client(_) => "fatal:client".to_owned(),
        Error::Acp(_) => "fatal:acp".to_owned(),
        Error::Agents(_) => "fatal:agents".to_owned(),
        Error::Json(_) => "fatal:json".to_owned(),
        Error::Io(e) => format!("fatal:io:{:?}", e.kind()),
        Error::Config(_) => "fatal:config".to_owned(),
        Error::NoMachine(_) => "fatal:no_machine".to_owned(),
        Error::MachineVersion { .. } => "fatal:machine_version".to_owned(),
        Error::Unreachable { .. } => "fatal:unreachable".to_owned(),
    }
}

fn serialize_record(mut record: CrashRecord) -> Option<String> {
    let mut line = serde_json::to_string(&record).ok()?;
    if line.len() >= MAX_RECORD {
        record.detail.clear();
        line = serde_json::to_string(&record).ok()?;
    }
    line.push('\n');
    Some(line)
}

fn append_record(path: &Path, record: CrashRecord) {
    let Some(line) = serialize_record(record) else {
        return;
    };
    if let Some(parent) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .ok();
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path);
    if let Ok(mut file) = file {
        file.write_all(line.as_bytes()).ok();
    }
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

fn rfc3339(secs: u64) -> String {
    let (days, rest) = (secs / 86_400 + 719_468, secs % 86_400);
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let (h, m, s) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}Z")
}

pub(crate) fn heartbeat(port: u16) {
    let started_at = rfc3339(unix_now());
    tokio::spawn(async move {
        let listener = bind(port).await;
        loop {
            if let Ok((stream, _)) = listener.accept().await {
                let crashed = CRASHED.load(Ordering::Acquire);
                tokio::spawn(answer(stream, started_at.clone(), crashed));
            }
        }
    });
}

async fn bind(port: u16) -> TcpListener {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut told = false;
    loop {
        match TcpListener::bind(addr).await {
            Ok(listener) => return listener,
            Err(e) if !told => {
                told = true;
                writeln!(io::stderr(), "shed serve: no /status on {addr} yet: {e}").ok();
            }
            Err(_) => {}
        }
        shed_core::clock::rest(Duration::from_secs(1)).await;
    }
}

async fn read_request_line<R: AsyncRead + Unpin>(stream: &mut R, buf: &mut [u8]) -> Option<usize> {
    let mut len = 0;
    while len < buf.len() {
        let n = stream.read(buf.get_mut(len..)?).await.ok()?;
        if n == 0 {
            break;
        }
        len += n;
        if buf.get(..len).is_some_and(|head| head.contains(&b'\n')) {
            break;
        }
    }
    (len > 0).then_some(len)
}

async fn answer<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    started_at: String,
    crashed: bool,
) {
    let mut head = [0u8; 1024];
    let read = shed_core::clock::timeout(
        Duration::from_secs(2),
        read_request_line(&mut stream, &mut head),
    )
    .await;
    let Ok(Some(n)) = read else { return };
    let request = head.get(..n).unwrap_or_default();
    let status = request.starts_with(b"GET /status ") || request.starts_with(b"GET /status?");
    let (code, body) = if status {
        let beat = Heartbeat {
            service: SERVICE,
            version: VERSION,
            started_at,
            crashed,
        };
        ("200 OK", serde_json::to_string(&beat).unwrap_or_default())
    } else {
        ("404 Not Found", String::new())
    };
    let reply = format!(
        "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(reply.as_bytes()).await.ok();
    stream.shutdown().await.ok();
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;

    use serde_json::Value;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::{
        CrashRecord, MAX_RECORD, answer, append_record, fatal_record, rfc3339, serialize_record,
    };
    use crate::Error;
    use crate::proto::VERSION;

    #[test]
    fn rfc3339_is_utc_calendar_time() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_797_239_523), "2026-12-14T09:12:03Z");
    }

    #[test]
    fn crash_record_serializes_as_one_jsonl_line_with_expected_fields() {
        let record = CrashRecord {
            kind: "panic",
            at: "2026-12-20T09:12:03Z".into(),
            version: VERSION,
            fingerprint: "panic:crates/shed/src/main.rs:40".into(),
            title: "unexpected state".into(),
            detail: "stack frame 0\nstack frame 1".into(),
        };
        let line = serialize_record(record).expect("serialized");
        assert!(line.ends_with('\n'));
        assert_eq!(line.lines().count(), 1);
        let parsed: Value = serde_json::from_str(line.trim_end()).expect("valid JSON");
        let keys: Vec<&str> = parsed
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["kind", "at", "version", "fingerprint", "title", "detail"]
        );
        assert_eq!(parsed["kind"], "panic");
        assert_eq!(parsed["at"], "2026-12-20T09:12:03Z");
        assert_eq!(parsed["version"], VERSION);
        assert_eq!(parsed["fingerprint"], "panic:crates/shed/src/main.rs:40");
        assert_eq!(parsed["title"], "unexpected state");
        assert_eq!(parsed["detail"], "stack frame 0\nstack frame 1");
    }

    #[test]
    fn oversize_detail_is_cleared_to_keep_jsonl_line_bounded() {
        let record = CrashRecord {
            kind: "panic",
            at: "2026-12-20T09:12:03Z".into(),
            version: VERSION,
            fingerprint: "panic:test.rs:1".into(),
            title: "boom".into(),
            detail: "x".repeat(MAX_RECORD),
        };
        let line = serialize_record(record).expect("serialized");
        assert!(line.len() < MAX_RECORD);
        let parsed: Value = serde_json::from_str(line.trim_end()).expect("valid JSON");
        assert_eq!(parsed["detail"], "");
        assert_eq!(parsed["title"], "boom");
    }

    #[test]
    fn fatal_record_captures_error_kind_and_message() {
        let err = Error::Io(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cannot open state",
        ));
        let record = fatal_record(&err);
        assert_eq!(record.kind, "fatal");
        assert_eq!(record.version, VERSION);
        assert_eq!(record.fingerprint, "fatal:io:PermissionDenied");
        assert_eq!(record.title, "cannot open state");
        assert_eq!(record.detail, "cannot open state");
    }

    #[test]
    fn append_record_creates_parent_directories_and_appends_lines() {
        let dir = crate::temp_dir("ops-append");
        let log = dir.join("nested/state/shed/crashes.jsonl");
        let first = CrashRecord {
            kind: "panic",
            at: "2026-12-20T09:00:00Z".into(),
            version: VERSION,
            fingerprint: "panic:a.rs:1".into(),
            title: "first".into(),
            detail: "d1".into(),
        };
        let second = fatal_record(&Error::Config("bad config".into()));
        append_record(&log, first);
        append_record(&log, second);
        let text = fs::read_to_string(&log).expect("read log");
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).expect("valid JSONL line"))
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["kind"], "panic");
        assert_eq!(lines[0]["title"], "first");
        assert_eq!(lines[1]["kind"], "fatal");
        assert_eq!(lines[1]["fingerprint"], "fatal:config");
        assert_eq!(lines[1]["title"], "bad config");
    }

    async fn call_status(request: &[u8], started_at: &str, crashed: bool) -> String {
        let (mut client, server) = tokio::io::duplex(64);
        let handle = tokio::spawn(answer(server, started_at.into(), crashed));
        client.write_all(request).await.unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).await.unwrap();
        handle.await.unwrap();
        reply
    }

    #[tokio::test]
    async fn answer_reads_a_split_status_request_line() {
        let (mut client, server) = tokio::io::duplex(64);
        let handle = tokio::spawn(answer(server, "2026-12-14T09:12:03Z".into(), false));
        client.write_all(b"GET ").await.unwrap();
        tokio::task::yield_now().await;
        client
            .write_all(b"/status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).await.unwrap();
        handle.await.unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 OK\r\n"), "{reply}");
        let body = reply.split_once("\r\n\r\n").unwrap().1;
        let beat: Value = serde_json::from_str(body).expect("status JSON");
        let keys: Vec<&str> = beat
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["service", "version", "started_at", "crashed"]);
        assert_eq!(beat["service"], "shed");
        assert_eq!(beat["version"], VERSION);
        assert_eq!(beat["started_at"], "2026-12-14T09:12:03Z");
        assert_eq!(beat["crashed"], false);
    }

    #[tokio::test]
    async fn answer_reports_crashed_true_and_404_for_other_paths() {
        let ok = call_status(
            b"GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            "2026-12-20T09:12:03Z",
            true,
        )
        .await;
        assert!(ok.starts_with("HTTP/1.1 200 OK\r\n"), "{ok}");
        let beat: Value = serde_json::from_str(ok.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(beat["crashed"], true);
        let missing = call_status(
            b"GET /other HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            "2026-12-20T09:12:03Z",
            false,
        )
        .await;
        assert!(
            missing.starts_with("HTTP/1.1 404 Not Found\r\n"),
            "{missing}"
        );
    }
}
