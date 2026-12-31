use std::fs::{self, File};
use std::io::{self, BufWriter, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use shed_proto::{EventKind, Method, Reported, SessionRecord};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::unix::pipe;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::Input;
use shed_client::Conn;
use shed_host::cloud::with_kept;
use shed_host::lane::transcript::{Preview, stdout_style};
use shed_host::lane::{Told, sessions, withdrawn};
use shed_host::older;

mod missed;
pub(super) use missed::Missed;
use missed::push_state;

const DRAIN_TIMEOUT: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_secs(1);

pub(crate) enum Out {
    Emit(EventKind),
    Session(String, bool),
    State(Reported),
    Say(String),
    Kept(Option<String>),
    Name(String),
}

pub(super) struct Lent(PathBuf, Arc<AtomicBool>);

impl Drop for Lent {
    fn drop(&mut self) {
        self.1.store(true, Ordering::SeqCst);
        UnixStream::connect(&self.0).ok();
        fs::remove_file(&self.0).ok();
    }
}

pub(super) fn lend(master: OwnedFd, at: &Path, missed: &Missed) -> io::Result<Lent> {
    fs::remove_file(at).ok();
    let listener = UnixListener::bind(at)?;
    fs::set_permissions(at, fs::Permissions::from_mode(0o600))?;
    let over = Arc::<AtomicBool>::default();
    let lent = Lent(at.to_owned(), Arc::clone(&over));
    let tell = missed.teller();
    shed_core::host::spawn(move || {
        for server in listener.incoming().flatten() {
            if over.load(Ordering::SeqCst) {
                return;
            }
            shed_host::fds::hand_over(&server, &[master.as_fd()], &tell()).ok();
        }
    });
    Ok(lent)
}

struct Tty {
    tx: pipe::Sender,
    pending: Vec<u8>,
    written: usize,
    dirty: bool,
}

impl Tty {
    fn new(file: File) -> Option<Self> {
        let tx = pipe::Sender::from_owned_fd_unchecked(file.into()).ok()?;
        Some(Self {
            tx,
            pending: Vec::new(),
            written: 0,
            dirty: false,
        })
    }

    fn pending(&self) -> bool {
        self.written < self.pending.len() || self.dirty
    }

    fn paint(&mut self, preview: &Preview) {
        let (cols, rows, color) = stdout_style();
        let lines = preview.draw(cols, color, rows - 1).join("\r\n");
        self.pending.clear();
        write!(&mut self.pending, "\x1b[H\x1b[2J{lines}\r\n").ok();
        self.written = 0;
        self.dirty = false;
    }

    fn queue(&mut self, preview: &Preview) -> bool {
        if self.written == 0 {
            self.paint(preview);
        } else {
            self.dirty = true;
        }
        self.flush(preview)
    }

    fn flush(&mut self, preview: &Preview) -> bool {
        loop {
            if self.written >= self.pending.len() {
                self.pending.clear();
                self.written = 0;
                if self.dirty {
                    self.paint(preview);
                } else {
                    return true;
                }
            }
            let rest = self.pending.get(self.written..).unwrap_or_default();
            match self.tx.try_write(rest) {
                Ok(0) => return false,
                Ok(n) => self.written += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return true,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
    }

    async fn write_ready(&mut self, preview: &Preview) -> bool {
        if self.tx.writable().await.is_err() {
            return false;
        }
        self.flush(preview)
    }

    async fn drain(&mut self, preview: &Preview) {
        let flush = async {
            while self.pending() {
                if !self.write_ready(preview).await {
                    return;
                }
            }
        };
        shed_core::clock::timeout(DRAIN_TIMEOUT, flush).await.ok();
    }
}

async fn flush_tty(tty: &mut Option<Tty>, preview: &Preview) -> bool {
    match tty.as_mut() {
        Some(tty) => tty.write_ready(preview).await,
        None => std::future::pending().await,
    }
}

pub(super) struct Writer {
    pub(super) transcript: Option<BufWriter<File>>,
    pub(super) state: PathBuf,
    pub(super) record: SessionRecord,
    pub(super) tty: Option<File>,
    pub(super) missed: Missed,
    pub(super) own: Option<Reported>,
    pub(super) kept: Option<String>,
    pub(super) server: Option<tokio::net::UnixStream>,
    pub(super) socket: PathBuf,
    pub(super) name: String,
    pub(super) preview: Preview,
    pub(super) syncer: Option<crate::cloud::Syncer>,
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

fn left_open(had: &str) -> String {
    let forms = had.lines().filter(|l| l.contains("\"event\":\"question"));
    let had = Told {
        forms: forms.filter_map(|l| serde_json::from_str(l).ok()).collect(),
        ..Told::default()
    };
    let lines = had.open().into_iter().map(|q| withdrawn(q.id.clone()));
    let lines = lines.filter_map(|kind| serde_json::to_string(&kind).ok());
    lines.map(|line| line + "\n").collect()
}

impl Writer {
    pub(super) async fn run(mut self, mut outs: UnboundedReceiver<Out>) -> Option<String> {
        let mut tty = self.tty.take().and_then(Tty::new);
        let mut batch = Vec::new();
        let mut calls = Vec::new();
        let mut scratch = Vec::new();
        let mut beat = std::pin::pin!(shed_core::clock::rest(Duration::ZERO));
        let heartbeat = shed_client::notification(Method::Heartbeat, &serde_json::json!({}));
        loop {
            tokio::select! {
                n = outs.recv_many(&mut batch, 4096) => if n == 0 {
                    if let Some(tty) = tty.as_mut() {
                        tty.drain(&self.preview).await;
                    }
                    return self.kept;
                },
                () = &mut beat => {
                    let sent = self.send(heartbeat.as_deref().unwrap_or_default()).await;
                    if sent {
                        self.missed.beat(&self.name);
                    }
                    beat.set(shed_core::clock::rest(if sent { shed_host::HEARTBEAT } else { RETRY }));
                    continue;
                }
                ok = flush_tty(&mut tty, &self.preview), if tty.as_ref().is_some_and(Tty::pending) => {
                    if !ok {
                        tty = None;
                    }
                    continue;
                }
            }
            let mut redraw = false;
            calls.clear();
            for out in batch.drain(..) {
                match out {
                    Out::Emit(mut kind) => {
                        older::zero(older::usage(&mut kind));
                        self.missed.emitted(&kind);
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
                    Out::State(report) => {
                        if report.state == "done"
                            && let Some(syncer) = &self.syncer
                        {
                            tokio::spawn(syncer.clone().sync());
                        }
                        self.own = Some(report);
                        self.report(&mut calls);
                    }
                    Out::Kept(kept) if kept != self.kept => {
                        self.kept = kept;
                        self.report(&mut calls);
                    }
                    Out::Session(..) | Out::Kept(_) => {}
                    Out::Name(name) => self.name = name,
                    Out::Say(line) => {
                        self.preview.say(line);
                        redraw = true;
                    }
                }
            }
            if let Some(transcript) = &mut self.transcript {
                transcript.flush().ok();
            }
            if !calls.is_empty() && !self.send(&calls).await {
                beat.set(shed_core::clock::rest(RETRY));
            }
            self.missed.keep(&self.name);
            if redraw && !tty.as_mut().is_none_or(|t| t.queue(&self.preview)) {
                tty = None;
            }
        }
    }

    fn report(&mut self, calls: &mut Vec<u8>) {
        let Some(mut report) = self.own.clone() else {
            return;
        };
        report.note = with_kept(report.note.take(), self.kept.as_deref());
        self.missed.reported(report.clone());
        push_state(calls, &self.name, report);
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
            EventKind::Session(shown) if !shown.questions.is_empty() => {
                shown.questions.clear();
                reserialize = true;
            }
            EventKind::Reply { .. } => {
                let _alone = sessions::alone(&self.state, &self.record.id);
                self.restamp();
                (self.record.turns, self.record.updated) =
                    (self.record.turns + 1, shed_core::clock::unix_now());
                sessions::write(&self.state, &self.record).ok();
            }
            EventKind::ToolCall { output, .. } => reserialize = output.take().is_some(),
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
        self.preview.push(kind)
    }

    fn restamp(&mut self) {
        if let Some(stamped) = sessions::read(&self.state, &self.record.id) {
            (self.record.labels, self.record.source) = (stamped.labels, stamped.source);
        }
    }

    fn open(&mut self, id: &str, resumed: bool, calls: &mut Vec<u8>) {
        self.restamp();
        let path = sessions::transcript(&self.state, id);
        let had = (fs::read_to_string(&path).ok()).filter(|_| resumed);
        let known = sessions::read(&self.state, id).filter(|_| resumed);
        let (tools, no_default_mcp) = (self.record.tools.take(), self.record.no_default_mcp);
        self.record = match known {
            Some(mut record) => {
                if let Some(tools) = tools {
                    record.tools = Some(tools);
                }
                if no_default_mcp {
                    record.no_default_mcp = true;
                }
                record
            }
            None => SessionRecord {
                id: id.to_owned(),
                agent: std::mem::take(&mut self.record.agent),
                cwd: std::mem::take(&mut self.record.cwd),
                labels: std::mem::take(&mut self.record.labels),
                source: self.record.source.take(),
                tools,
                no_default_mcp,
                updated: shed_core::clock::unix_now(),
                ..SessionRecord::default()
            },
        };
        self.transcript = (sessions::create(&path, resumed).ok()).map(BufWriter::new);
        sessions::write(&self.state, &self.record).ok();
        let mut had = had.unwrap_or_default();
        let left = left_open(&had);
        if let Some(transcript) = &mut self.transcript {
            transcript.write_all(left.as_bytes()).ok();
        }
        had.push_str(&left);
        calls.reserve(had.len().saturating_add(had.len() / 2));
        for line in had.lines() {
            let Ok(kind) = serde_json::from_str::<EventKind>(line) else {
                continue;
            };
            push_emit(calls, &self.name, line.trim().as_bytes(), true);
            self.preview.push(kind);
        }
    }

    async fn send(&mut self, calls: &[u8]) -> bool {
        if self.missed.taken() {
            self.server = None;
        }
        for _ in 0..2 {
            let mut missed: &[u8] = &[];
            if self.server.is_none() {
                missed = self.missed.on_connect();
                let socket = Conn::connect(&self.socket).ok().map(|c| c.split().1);
                let socket = socket.filter(|s| s.set_nonblocking(true).is_ok());
                self.server = socket.and_then(|s| tokio::net::UnixStream::from_std(s).ok());
            }
            let Some(server) = &mut self.server else {
                return false;
            };
            let both = async {
                server.write_all(missed).await?;
                server.write_all(calls).await
            };
            let wrote = shed_core::clock::timeout(shed_host::WRITE_TIMEOUT, both).await;
            if matches!(wrote, Ok(Ok(()))) {
                return true;
            }
            self.server = None;
        }
        false
    }
}

pub(super) async fn read_input(
    mut stdin: shed_core::runner::Outlet,
    inputs: UnboundedSender<Input>,
) {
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
                    let starts = |w: &[u8]| matches!(w, [0x1e, b'{' | b'"']);
                    let frame = line.windows(2).rposition(starts).unwrap_or(0);
                    let text = String::from_utf8_lossy(&line.split_off(frame)).into_owned();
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
                0x15 => {
                    line.clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    use shed_core::clock::PATIENCE;
    use shed_proto::AcpUsage;
    use std::io::{BufRead as _, Read as _};
    use std::os::unix::net::UnixStream;
    use std::sync::Mutex;
    use tokio::sync::mpsc::unbounded_channel;

    fn nonblocking_pair() -> (UnixStream, File) {
        let (reader, writer) = UnixStream::pair().unwrap();
        reader.set_read_timeout(Some(PATIENCE)).unwrap();
        let file = File::from(OwnedFd::from(writer));
        rustix::io::ioctl_fionbio(&file, true).unwrap();
        (reader, file)
    }

    fn writer(state: PathBuf, tty: Option<File>) -> Writer {
        Writer {
            transcript: None,
            state,
            record: SessionRecord::default(),
            tty,
            missed: Missed::default(),
            own: None,
            kept: None,
            server: None,
            socket: PathBuf::from("/nonexistent/shed-test.sock"),
            name: "t".to_owned(),
            preview: Preview::default(),
            syncer: None,
        }
    }

    #[test]
    fn a_fresh_session_in_the_same_lane_takes_the_labels_set_on_the_one_before() {
        let state = crate::temp_dir("writer-labels").join("state.json");
        let mut writer = writer(state.clone(), None);
        writer.open("one", false, &mut Vec::new());
        let labels = [("title".to_owned(), "mine".to_owned())].into();
        let on = (&labels, Some("desktop"));
        assert!(sessions::stamp(&state, "one", on, Duration::ZERO));
        writer.open("two", false, &mut Vec::new());
        let two = sessions::read(&state, "two").unwrap();
        assert_eq!((&two.labels, two.source.as_deref()), on);
    }

    #[tokio::test]
    async fn bug_927_only_a_frame_is_split_from_the_line_typed_before_it() {
        let (tx, mut rx) = unbounded_channel();
        let sent = shed_proto::frame(&Input::Prompt("sent".to_owned()));
        let typed = format!("abc\x1edef\rhalf{sent} line\ra\x1eb{sent}\r");
        read_input(Box::new(io::Cursor::new(typed.into_bytes())), tx).await;
        let mut turns = Vec::new();
        while let Some(input) = rx.recv().await {
            turns.push(input);
        }
        let want = ["abc\x1edef", "sent", "half line", "sent", "a\x1eb"];
        assert_eq!(turns, want.map(|t| Input::Prompt(t.to_owned())));
    }

    type Task = tokio::task::JoinHandle<Option<String>>;

    fn spawn_writer(tty_file: File) -> (UnboundedSender<Out>, Arc<Mutex<Told>>, Task) {
        let (tx, rx) = unbounded_channel();
        let writer = writer(PathBuf::new(), Some(tty_file));
        let reported = Arc::clone(&writer.missed.told);
        let task = tokio::spawn(writer.run(rx));
        (tx, reported, task)
    }

    async fn wait_state(told: &Arc<Mutex<Told>>, want: &str, msg: &str) {
        let deadline = shed_core::clock::now() + PATIENCE;
        while crate::lock(told)
            .reported
            .as_ref()
            .is_none_or(|r| r.state != want)
        {
            assert!(shed_core::clock::now() < deadline, "{msg}");
            tokio::task::yield_now().await;
        }
    }

    #[test]
    fn a_form_an_old_transcript_left_open_is_closed_and_an_answered_one_is_not() {
        let asked =
            |id: &str| format!("{{\"event\":\"question\",\"id\":\"{id}\",\"message\":\"m\"}}\n");
        let answered = "{\"event\":\"question_closed\",\"id\":\"q1\",\"outcome\":\"accept\"}\n";
        let had = [asked("q1"), answered.to_owned(), asked("q2")].concat();
        let closed = "{\"event\":\"question_closed\",\"id\":\"q2\",\"outcome\":\"withdrawn\"}\n";
        assert_eq!(left_open(&had), closed);
        assert_eq!(left_open(&(had + closed)), "");
    }

    #[test]
    fn an_emit_line_wraps_the_event_and_marks_a_replay() {
        let line = |kind: &[u8], replay| {
            let mut out = b"before\n".to_vec();
            push_emit(&mut out, "a\"b", kind, replay);
            String::from_utf8(out).unwrap()
        };
        let head = r#"{"jsonrpc":"2.0","method":"emit","params":{"name":"a\"b""#;
        assert_eq!(
            line(br#"{"kind":"x"}"#, false),
            format!("before\n{head},\"kind\":\"x\"}}}}\n")
        );
        assert_eq!(
            line(br#"{"kind":"x"}"#, true),
            format!("before\n{head},\"kind\":\"x\",\"replay\":true}}}}\n")
        );
        assert_eq!(line(b"{}", false), format!("before\n{head}}}}}\n"));
        for bad in [&b"[1]"[..], b"", b"{"] {
            assert_eq!(line(bad, true), "before\n", "{bad:?}");
        }
    }

    #[tokio::test]
    async fn a_usage_without_a_window_is_logged_and_sent_in_the_shape_the_release_before_reads() {
        let dir = crate::temp_dir("writer-window");
        let (mut server, lane) = UnixStream::pair().unwrap();
        lane.set_nonblocking(true).unwrap();
        let mut writer = writer(dir.join("state.json"), None);
        writer.server = Some(tokio::net::UnixStream::from_std(lane).unwrap());
        let (tx, rx) = unbounded_channel();
        tx.send(Out::Session("one".to_owned(), false)).unwrap();
        tx.send(Out::Emit(EventKind::Usage(AcpUsage::default())))
            .unwrap();
        drop(tx);
        writer.run(rx).await;
        let window = r#""event":"usage","used":0,"size":0"#;
        let kept = fs::read_to_string(sessions::transcript(&dir.join("state.json"), "one"));
        assert_eq!(kept.unwrap(), format!("{{{window}}}\n"));
        let mut heard = String::new();
        server.read_to_string(&mut heard).unwrap();
        assert!(heard.contains(window), "{heard}");
    }

    fn hears(listener: UnixListener, calls: usize) -> tokio::sync::oneshot::Receiver<Vec<String>> {
        let (say, heard) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let (mut lane, _) = listener.accept().unwrap();
            lane.set_read_timeout(Some(PATIENCE)).unwrap();
            let mut lines = io::BufReader::new(lane.try_clone().unwrap()).lines();
            let hello = lines.next().unwrap().unwrap();
            let hello: serde_json::Value = serde_json::from_str(&hello).unwrap();
            let reply =
                serde_json::json!({"jsonrpc": "2.0", "id": hello["id"], "result": hello["params"]});
            lane.write_all(format!("{reply}\n").as_bytes()).unwrap();
            let calls = lines.by_ref().take(calls).map(|line| {
                let call: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
                call["method"].as_str().unwrap().to_owned()
            });
            say.send(calls.collect::<Vec<_>>()).unwrap();
        });
        heard
    }

    #[tokio::test]
    async fn a_lane_that_was_taken_over_writes_no_more_to_the_old_server() {
        let dir = crate::temp_dir("writer-taken");
        let (old, lane) = UnixStream::pair().unwrap();
        old.set_read_timeout(Some(PATIENCE)).unwrap();
        lane.set_nonblocking(true).unwrap();
        let mut writer = writer(dir.join("state.json"), None);
        writer.server = Some(tokio::net::UnixStream::from_std(lane).unwrap());
        writer.socket = dir.join("s.sock");
        let heard = hears(UnixListener::bind(&writer.socket).unwrap(), 1);
        let at = dir.join("pty.sock");
        let _lent = lend(File::open("/dev/null").unwrap().into(), &at, &writer.missed).unwrap();
        let state = |state: &str| {
            Out::State(Reported {
                state: state.to_owned(),
                ..Reported::default()
            })
        };
        let (tx, rx) = unbounded_channel();
        tx.send(state("working")).unwrap();
        let task = tokio::spawn(writer.run(rx));
        let old = tokio::task::spawn_blocking(move || {
            let mut lines = io::BufReader::new(&old).lines().map(Result::unwrap);
            let said: Vec<String> = lines.by_ref().take(2).collect();
            assert!(said.iter().any(|l| l.contains("working")), "{said:?}");
            old
        });
        let old = old.await.unwrap();
        let taken = UnixStream::connect(&at).unwrap();
        let (fds, said) = shed_host::fds::take_over(&taken, 4096).unwrap();
        let said: Told = serde_json::from_slice(&said).unwrap();
        assert_eq!(
            (fds.len(), said.reported.unwrap().state),
            (1, "working".to_owned())
        );
        tx.send(state("done")).unwrap();
        drop(tx);
        task.await.unwrap();
        let mut heard_after = String::new();
        (&old).read_to_string(&mut heard_after).unwrap();
        assert_eq!(heard_after, "", "the old server's end gets nothing more");
        assert_eq!(heard.await.unwrap(), ["state"]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_form_the_server_missed_reaches_it_once_it_listens_again() {
        let dir = crate::temp_dir("writer-missed");
        let mut writer = writer(dir.join("state.json"), None);
        writer.socket = dir.join("s.sock");
        let (at, told) = (writer.socket.clone(), Arc::clone(&writer.missed.told));
        let (tx, rx) = unbounded_channel();
        let question = shed_proto::Question {
            id: "q1".to_owned(),
            ..shed_proto::Question::default()
        };
        tx.send(Out::Emit(EventKind::Question(Box::new(question))))
            .unwrap();
        tx.send(Out::State(Reported {
            state: "blocked".to_owned(),
            ..Reported::default()
        }))
        .unwrap();
        let task = tokio::spawn(writer.run(rx));
        wait_state(&told, "blocked", "the writer never ran").await;
        let listener = UnixListener::bind(&at).unwrap();
        let heard = hears(listener, 3);
        assert_eq!(heard.await.unwrap(), ["emit", "state", "heartbeat"]);
        drop(tx);
        task.await.unwrap();
    }

    #[tokio::test]
    async fn a_command_s_output_is_sent_and_never_logged() {
        let dir = crate::temp_dir("writer-output");
        let (mut server, lane) = UnixStream::pair().unwrap();
        lane.set_nonblocking(true).unwrap();
        let mut writer = writer(dir.join("state.json"), None);
        writer.server = Some(tokio::net::UnixStream::from_std(lane).unwrap());
        let (tx, rx) = unbounded_channel();
        tx.send(Out::Session("one".to_owned(), false)).unwrap();
        let call = r#""event":"tool_call","id":"c","title":"env","status":"completed""#;
        let printed = format!(r#"{{{call},"output":{{"text":"KEY=1"}}}}"#);
        let kind = serde_json::from_str(&printed).unwrap();
        tx.send(Out::Emit(kind)).unwrap();
        drop(tx);
        writer.run(rx).await;
        let kept = fs::read_to_string(sessions::transcript(&dir.join("state.json"), "one"));
        assert_eq!(kept.unwrap(), format!("{{{call}}}\n"));
        let mut heard = String::new();
        server.read_to_string(&mut heard).unwrap();
        assert!(heard.contains(r#""output":{"text":"KEY=1"}"#), "{heard}");
    }

    #[tokio::test]
    async fn a_kept_ref_stays_in_every_report_until_a_sync_succeeds() {
        let dir = crate::temp_dir("writer-kept");
        let (mut server, lane) = UnixStream::pair().unwrap();
        lane.set_nonblocking(true).unwrap();
        let mut writer = writer(dir.join("state.json"), None);
        writer.server = Some(tokio::net::UnixStream::from_std(lane).unwrap());
        let told = Arc::clone(&writer.missed.told);
        let (tx, rx) = unbounded_channel();
        let state = |state: &str, note: Option<&str>| {
            Out::State(Reported {
                state: state.to_owned(),
                note: note.map(str::to_owned),
                ..Reported::default()
            })
        };
        let kept = || Out::Kept(Some("cloud sync: kept".to_owned()));
        for out in [
            Out::Kept(None),
            state("done", Some("end_turn")),
            kept(),
            kept(),
            state("working", None),
            state("done", Some("end_turn")),
            Out::Kept(None),
        ] {
            tx.send(out).unwrap();
        }
        drop(tx);
        writer.run(rx).await;
        let mut heard = String::new();
        server.read_to_string(&mut heard).unwrap();
        let states = heard.lines().filter_map(|line| {
            let call: serde_json::Value = serde_json::from_str(line).unwrap();
            (call["method"] == "state").then(|| {
                let of = |key: &str| call["params"][key].as_str().unwrap_or("-").to_owned();
                format!("{}: {}", of("state"), of("note"))
            })
        });
        assert_eq!(
            states.collect::<Vec<_>>(),
            [
                "done: end_turn",
                "done: end_turn; cloud sync: kept",
                "working: cloud sync: kept",
                "done: end_turn; cloud sync: kept",
                "done: end_turn",
            ]
        );
        let last = crate::lock(&told).reported.clone().unwrap();
        assert_eq!(last.note.as_deref(), Some("end_turn"));
    }

    #[tokio::test(start_paused = true)]
    async fn tty_redraw_retries_after_would_block_without_stalling_writer() {
        let (mut reader, mut tty_file) = nonblocking_pair();
        let mut fill = 0usize;
        let junk = [b'x'; 4096];
        loop {
            match tty_file.write(&junk) {
                Ok(0) => break,
                Ok(n) => fill += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("fill failed: {e}"),
            }
        }
        assert!(fill > 0);
        let (tx, reported, task) = spawn_writer(tty_file);
        tx.send(Out::Say("first line".to_owned())).unwrap();
        tx.send(Out::Say("final execute line".to_owned())).unwrap();
        tx.send(Out::State(Reported {
            state: "done".to_owned(),
            ..Reported::default()
        }))
        .unwrap();
        wait_state(&reported, "done", "writer stalled while tty was full").await;
        drop(tx);
        let read_task = tokio::task::spawn_blocking(move || {
            let mut drained = Vec::new();
            reader.read_to_end(&mut drained).unwrap();
            drained
        });
        task.await.unwrap();
        let drained = read_task.await.unwrap();
        let after = String::from_utf8_lossy(drained.get(fill..).unwrap_or_default());
        assert!(
            after.contains("final execute line"),
            "missing final frame after drain: {after:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn tty_flushes_dirty_redraw_after_partial_frame_completes() {
        let (mut reader, tty_file) = nonblocking_pair();
        let mut tty = Tty::new(tty_file).unwrap();
        let mut preview = Preview::default();
        let chunk = b"partial-frame-";
        tty.pending = chunk.repeat(65_536);
        assert!(tty.write_ready(&preview).await);
        assert!(tty.written > 0 && tty.written < tty.pending.len());
        let first_len = tty.pending.len();
        preview.say("after partial".to_owned());
        assert!(tty.queue(&preview));
        assert!(tty.dirty);
        let read_task = tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            reader.read_to_end(&mut out).unwrap();
            out
        });
        while tty.pending() {
            tty.drain(&preview).await;
        }
        drop(tty);
        let out = read_task.await.unwrap();
        assert_eq!(out.get(..chunk.len()), Some(chunk.as_slice()));
        let tail = String::from_utf8_lossy(out.get(first_len..).unwrap_or_default());
        assert!(
            tail.contains("after partial\r\n"),
            "missing dirty redraw after partial frame: {tail:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn tty_drop_on_closed_reader_does_not_stall_writer() {
        let (reader, tty_file) = nonblocking_pair();
        drop(reader);
        let (tx, reported, task) = spawn_writer(tty_file);
        tx.send(Out::Say("while closed".to_owned())).unwrap();
        tx.send(Out::State(Reported {
            state: "step1".to_owned(),
            ..Reported::default()
        }))
        .unwrap();
        wait_state(&reported, "step1", "writer stalled after tty write error").await;
        tx.send(Out::Say("after tty closed".to_owned())).unwrap();
        tx.send(Out::State(Reported {
            state: "done".to_owned(),
            ..Reported::default()
        }))
        .unwrap();
        wait_state(
            &reported,
            "done",
            "writer stalled after dropping broken tty",
        )
        .await;
        drop(tx);
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("writer did not exit after channel close")
            .unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn bug_811_tty_redraw_delivers_latest_frame_across_repeated_would_block() {
        let (mut reader, mut tty_file) = nonblocking_pair();
        let mut fill = 0usize;
        for size in [4096, 1] {
            let junk = vec![b'z'; size];
            loop {
                match tty_file.write(&junk) {
                    Ok(0) => break,
                    Ok(n) => fill += n,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => panic!("fill failed: {e}"),
                }
            }
        }
        assert!(fill > 0);
        let mut still_full = tty_file.try_clone().unwrap();
        let (tx, reported, task) = spawn_writer(tty_file);
        let frames = (0..8).map(|i| format!("frame-{i}"));
        for (i, line) in frames.chain(["bug-811-final-frame".to_owned()]).enumerate() {
            let state = format!("redrawn-{i}");
            tx.send(Out::Say(line)).unwrap();
            tx.send(Out::State(Reported {
                state: state.clone(),
                ..Reported::default()
            }))
            .unwrap();
            wait_state(&reported, &state, "writer stalled on repeated backpressure").await;
            let kind = still_full.write(b"z").map_err(|e| e.kind());
            assert_eq!(
                kind,
                Err(io::ErrorKind::WouldBlock),
                "not full at redraw {i}"
            );
        }
        drop((tx, still_full));
        let read_task = tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            reader.read_to_end(&mut out).unwrap();
            out
        });
        task.await.unwrap();
        let out = read_task.await.unwrap();
        let tail = String::from_utf8_lossy(out.get(fill..).unwrap_or_default());
        assert!(
            tail.contains("bug-811-final-frame"),
            "missing latest frame after repeated WouldBlock: {tail:?}"
        );
    }
}
