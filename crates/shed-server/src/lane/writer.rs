use std::fs::{self, File};
use std::io::{self, BufWriter, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use shed_proto::{EventKind, Method, Reported, SessionRecord, StateParams};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::transcript::{Preview, stdout_style};
use super::{Input, sessions};
use shed_client::Conn;

pub(crate) enum Out {
    Emit(EventKind),
    Session(String, bool),
    State(Reported),
    Say(String),
    Name(String),
}

pub(super) fn lend(
    master: OwnedFd,
    at: &Path,
    reported: Arc<Mutex<Option<Reported>>>,
) -> io::Result<()> {
    fs::remove_file(at).ok();
    let listener = UnixListener::bind(at)?;
    fs::set_permissions(at, fs::Permissions::from_mode(0o600))?;
    std::thread::spawn(move || {
        for server in listener.incoming().flatten() {
            let said = serde_json::to_vec(&*crate::lock(&reported)).unwrap_or_default();
            crate::handover::hand_over(&server, &[master.as_fd()], &said).ok();
        }
    });
    Ok(())
}

pub(super) struct Writer {
    pub(super) transcript: Option<BufWriter<File>>,
    pub(super) state: PathBuf,
    pub(super) record: SessionRecord,
    pub(super) tty: Option<File>,
    pub(super) reported: Arc<Mutex<Option<Reported>>>,
    pub(super) server: Option<tokio::net::UnixStream>,
    pub(super) socket: PathBuf,
    pub(super) name: String,
    pub(super) preview: Preview,
}

fn push_emit(out: &mut Vec<u8>, name: &str, kind_json: &[u8], replay: bool) {
    let Some(inner) = kind_json
        .strip_prefix(b"{")
        .and_then(|rest| rest.strip_suffix(b"}"))
    else {
        return;
    };
    out.extend_from_slice(br#"{"jsonrpc":"2.0","method":"emit","params":{"name":"#);
    serde_json::to_writer(&mut *out, name).ok();
    if !inner.is_empty() {
        out.push(b',');
        out.extend_from_slice(inner);
    }
    if replay {
        out.extend_from_slice(br#","replay":true"#);
    }
    out.extend_from_slice(b"}}\n");
}

impl Writer {
    pub(super) async fn run(mut self, mut outs: UnboundedReceiver<Out>) {
        let mut batch = Vec::new();
        let mut calls = Vec::new();
        let mut scratch = Vec::new();
        let mut beat = tokio::time::interval(crate::HEARTBEAT);
        let heartbeat = shed_client::notification(Method::Heartbeat, &serde_json::json!({}));
        loop {
            tokio::select! {
                n = outs.recv_many(&mut batch, 4096) => if n == 0 { return },
                _ = beat.tick() => {
                    self.send(heartbeat.as_deref().unwrap_or_default()).await;
                    continue;
                }
            }
            let mut redraw = false;
            calls.clear();
            for out in batch.drain(..) {
                match out {
                    Out::Emit(kind) => {
                        scratch.clear();
                        if serde_json::to_writer(&mut scratch, &kind).is_ok() {
                            push_emit(&mut calls, &self.name, &scratch, false);
                        }
                        redraw |= !matches!(kind, EventKind::Phase { .. })
                            && self.keep(kind, &mut scratch);
                    }
                    Out::Session(id, resumed) if id != self.record.id => {
                        redraw = true;
                        self.open(&id, resumed, &mut calls);
                    }
                    Out::Session(..) => {}
                    Out::State(report) => {
                        *crate::lock(&self.reported) = Some(report.clone());
                        let params = StateParams {
                            name: self.name.clone(),
                            report,
                        };
                        calls.extend_from_slice(br#"{"jsonrpc":"2.0","method":"state","params":"#);
                        serde_json::to_writer(&mut calls, &params).ok();
                        calls.extend_from_slice(b"}\n");
                    }
                    Out::Name(name) => self.name = name,
                    Out::Say(line) => {
                        self.preview.blocks.push(Err(line));
                        redraw = true;
                    }
                }
            }
            if let Some(transcript) = &mut self.transcript {
                transcript.flush().ok();
            }
            if !calls.is_empty() {
                self.send(&calls).await;
            }
            if let Some(tty) = self.tty.as_mut().filter(|_| redraw) {
                let (cols, rows, color) = stdout_style();
                let lines = self.preview.draw(cols, color, rows - 1).join("\r\n");
                write!(tty, "\x1b[H\x1b[2J{lines}\r\n").ok();
            }
        }
    }

    fn keep(&mut self, mut kind: EventKind, scratch: &mut Vec<u8>) -> bool {
        let mut reserialize = false;
        match &mut kind {
            EventKind::Turn { agent, prompt } => {
                if !agent.is_empty() {
                    agent.clear();
                    reserialize = true;
                }
                if self.record.title.is_empty() {
                    self.record.title = sessions::title(prompt);
                }
            }
            EventKind::Reply { .. } => {
                if let Some(stamped) = sessions::read(&self.state, &self.record.id) {
                    (self.record.labels, self.record.source) = (stamped.labels, stamped.source);
                }
                (self.record.turns, self.record.updated) =
                    (self.record.turns + 1, shed_core::clock::unix_now());
                sessions::write(&self.state, &self.record).ok();
            }
            _ => {}
        }
        if let Some(transcript) = &mut self.transcript {
            if reserialize {
                scratch.clear();
                serde_json::to_writer(&mut *scratch, &kind).ok();
            }
            transcript.write_all(scratch).ok();
            transcript.write_all(b"\n").ok();
        }
        Preview::wants(&kind) && self.preview.push(kind)
    }

    fn open(&mut self, id: &str, resumed: bool, calls: &mut Vec<u8>) {
        let path = sessions::transcript(&self.state, id);
        let had = (fs::read_to_string(&path).ok()).filter(|_| resumed);
        let known = sessions::read(&self.state, id).filter(|_| resumed);
        self.record = known.unwrap_or_else(|| SessionRecord {
            id: id.to_owned(),
            agent: std::mem::take(&mut self.record.agent),
            cwd: std::mem::take(&mut self.record.cwd),
            labels: std::mem::take(&mut self.record.labels),
            source: self.record.source.take(),
            updated: shed_core::clock::unix_now(),
            ..SessionRecord::default()
        });
        self.transcript = (sessions::create(&path, resumed).ok()).map(BufWriter::new);
        sessions::write(&self.state, &self.record).ok();
        let had = had.unwrap_or_default();
        calls.reserve(had.len().saturating_add(had.len() / 2));
        for line in had.lines() {
            let Ok(kind) = serde_json::from_str::<EventKind>(line) else {
                continue;
            };
            push_emit(calls, &self.name, line.trim().as_bytes(), true);
            if Preview::wants(&kind) {
                self.preview.push(kind);
            }
        }
    }

    async fn send(&mut self, calls: &[u8]) {
        for _ in 0..2 {
            if self.server.is_none() {
                let socket = Conn::connect(&self.socket).ok().map(|c| c.split().1);
                let socket = socket.filter(|s| s.set_nonblocking(true).is_ok());
                self.server = socket.and_then(|s| tokio::net::UnixStream::from_std(s).ok());
            }
            let Some(server) = &mut self.server else {
                return;
            };
            let wrote = tokio::time::timeout(crate::WRITE_TIMEOUT, server.write_all(calls)).await;
            if matches!(wrote, Ok(Ok(()))) {
                return;
            }
            self.server = None;
        }
    }
}

pub(super) async fn read_input(inputs: UnboundedSender<Input>) {
    let mut stdin = tokio::io::stdin();
    let mut line = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(n @ 1..) = stdin.read(&mut buf).await {
        for &b in buf.iter().take(n) {
            let input = match b {
                0x1b | 0x03 => {
                    line.clear();
                    Some(Input::Cancel)
                }
                b'\r' | b'\n' => {
                    let text = String::from_utf8_lossy(&line).into_owned();
                    line.clear();
                    match text.strip_prefix('\x1e') {
                        Some(json) => serde_json::from_str(json).ok(),
                        None if text.trim().is_empty() => None,
                        None => Some(Input::Prompt(text)),
                    }
                }
                0x7f => {
                    line.pop();
                    None
                }
                b => {
                    line.push(b);
                    None
                }
            };
            if let Some(input) = input
                && inputs.send(input).is_err()
            {
                return;
            }
        }
    }
}
