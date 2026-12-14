use std::backtrace::Backtrace;
use std::io::{self, Write as _};
use std::net::{Ipv4Addr, SocketAddr};
use std::panic::{self, PanicHookInfo};
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use crate::clock::unix_now;
use crate::proto::VERSION;

const SERVICE: &str = "shed";
const MAX_RECORD: usize = 8192;

#[derive(Serialize)]
struct Record {
    beacon: u8,
    kind: &'static str,
    service: &'static str,
    at: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fingerprint: Option<String>,
    detail: String,
    pid: i32,
    version: &'static str,
}

#[derive(Serialize)]
struct Heartbeat {
    beacon: u8,
    service: &'static str,
    version: &'static str,
    started_at: String,
    status: &'static str,
    message: &'static str,
}

/// Writes one beacon record line to stderr, the service's log, for each panic, then runs the default hook.
pub fn record_panics() {
    let default = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        io::stderr().write_all(panic_line(info).as_bytes()).ok();
        default(info);
    }));
}

fn panic_line(info: &PanicHookInfo<'_>) -> String {
    let message = info.payload_as_str().unwrap_or("panic");
    let mut record = Record {
        beacon: 1,
        kind: "panic",
        service: SERVICE,
        at: rfc3339(unix_now()),
        message: cut(message.lines().next().unwrap_or_default(), 500),
        fingerprint: (info.location()).map(|l| cut(&format!("{}:{}", l.file(), l.line()), 128)),
        detail: cut(&Backtrace::force_capture().to_string(), 4000),
        pid: rustix::process::getpid().as_raw_nonzero().get(),
        version: VERSION,
    };
    let mut line = serde_json::to_string(&record).unwrap_or_default();
    if line.len() >= MAX_RECORD {
        record.detail.clear();
        line = serde_json::to_string(&record).unwrap_or_default();
    }
    line + "\n"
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
                tokio::spawn(answer(stream, started_at.clone()));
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
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn answer(mut stream: TcpStream, started_at: String) {
    let mut head = [0u8; 1024];
    let read = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut head)).await;
    let Ok(Ok(n)) = read else { return };
    let request = head.get(..n).unwrap_or_default();
    let status = request.starts_with(b"GET /status ") || request.starts_with(b"GET /status?");
    let (code, body) = if status {
        let beat = Heartbeat {
            beacon: 1,
            service: SERVICE,
            version: VERSION,
            started_at,
            status: "ok",
            message: "",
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
    use super::rfc3339;

    #[test]
    fn rfc3339_is_utc_calendar_time() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_797_239_523), "2026-12-14T09:12:03Z");
    }
}
