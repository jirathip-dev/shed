use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::net::Shutdown;
use std::os::unix::fs::symlink;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{fs, thread};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use shed_proto::flow::{Flow, Life};
use shed_proto::{
    CheckParams, CheckReply, ErrorCode, Event, EventKind, EventsParams, ExecParams, ExecResult,
    FileParams, Hello, Input, Line, LsParams, Method, ReadParams, ReadResult, Reported, Request,
    Response, RpcError, Run, RunParams, ScreenUpdate, SendParams, StateParams, SteerOutcome,
    Target, TerminalInfo, WaitOutcome, WaitParams, WaitResult, WatchParams,
};

type Handler = Arc<dyn Fn(&mut World, Value) -> Result<Value, RpcError> + Send + Sync>;
type Builtin = fn(&mut World, Value) -> Result<Value, RpcError>;

#[derive(Clone)]
enum Reply {
    Given(Result<Value, RpcError>),
    Handled(Handler),
    Hangup,
}

#[derive(Default)]
struct Book {
    replies: Vec<(Method, Reply)>,
    seen: Vec<(Method, Value)>,
    world: World,
    conns: Vec<UnixStream>,
    open: usize,
    stopped: bool,
}

#[derive(Default)]
struct Hub {
    book: Mutex<Book>,
    changed: Condvar,
}

/// A handle on a server's [`World`] a test can move into a thread of its own, e.g. one reading a real child.
#[derive(Clone)]
pub struct Shared(Arc<Hub>);

#[derive(Default)]
pub struct World {
    /// The terminals, by name.
    pub terminals: BTreeMap<String, TerminalInfo>,
    /// The files `file.read` and `file.write` use, by path.
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    cues: BTreeMap<String, VecDeque<String>>,
    execs: Vec<(Vec<String>, ExecResult)>,
    kept: Vec<Event>,
    seq: u64,
    floor: u64,
    pids: i32,
    churn: bool,
    screens: BTreeMap<String, String>,
    subs: Vec<(BTreeMap<String, String>, UnixStream)>,
    held: Vec<(Method, Option<String>)>,
}

/// A fake server on a socket in a temp folder of its own; dropping it stops it and removes the folder.
pub struct Server {
    dir: PathBuf,
    socket: PathBuf,
    hub: Arc<Hub>,
}

const CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/fake-cli.sh");

impl Server {
    pub fn start() -> io::Result<Self> {
        let dir = folder()?;
        let socket = dir.join("shed.sock");
        let bound = write_cli(&dir).and_then(|()| UnixListener::bind(&socket));
        let listener = match bound {
            Ok(listener) => listener,
            Err(e) => {
                fs::remove_dir_all(&dir).ok();
                return Err(e);
            }
        };
        let hub = Arc::<Hub>::default();
        let shared = Arc::clone(&hub);
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let mut book = lock(&shared);
                if book.stopped {
                    return;
                }
                if let Ok(conn) = stream.try_clone() {
                    book.conns.push(conn);
                }
                book.open += 1;
                drop(book);
                let hub = Arc::clone(&shared);
                thread::spawn(move || {
                    serve(stream, &hub);
                    edit(&hub, |book| book.open -= 1);
                });
            }
        });
        Ok(Self { dir, socket, hub })
    }

    /// The socket to give the client.
    #[must_use]
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// Answers `method` with `result` from now on; a streamed method's array is its items, one line each.
    pub fn answer(&self, method: Method, result: Value) {
        self.set(method, Reply::Given(Ok(result)));
    }

    /// Answers `method` with `error` from now on.
    pub fn fail(&self, method: Method, error: RpcError) {
        self.set(method, Reply::Given(Err(error)));
    }

    /// Answers `method` with `handler`'s result for its params from now on, over the built-in one.
    pub fn handle(
        &self,
        method: Method,
        handler: impl Fn(&mut World, Value) -> Result<Value, RpcError> + Send + Sync + 'static,
    ) {
        self.set(method, Reply::Handled(Arc::new(handler)));
    }

    /// Answers `tools.check` and tool-enabled `run` against one synthetic plan, refusing mismatches, missing tools and invalid warm or raw MCP runs before creating a terminal.
    pub fn tool_plan(&self, expected: CheckParams, reply: CheckReply) {
        let check = expected.clone();
        let refusal = (!reply.missing.is_empty()).then(|| {
            let lines: Vec<String> = reply.missing.iter().map(ToString::to_string).collect();
            lines.join("; ")
        });
        self.handle(Method::ToolsCheck, move |_, value| {
            if params::<CheckParams>(value)? != check {
                return Err(RpcError::new(
                    ErrorCode::InvalidParams,
                    "unexpected tool plan",
                ));
            }
            Ok(json!(reply))
        });
        self.handle(Method::Run, move |world, value| {
            let run: RunParams = params(value)?;
            if let Some(tools) = &run.tools {
                if run.warm || !run.mcp_servers.is_empty() || run.acp.is_none() {
                    return Err(RpcError::new(
                        ErrorCode::InvalidParams,
                        "tools need acp and take no warm or mcp_servers",
                    ));
                }
                if run.acp.as_ref() != Some(&expected.agent) || tools != &expected.tools {
                    return Err(RpcError::new(
                        ErrorCode::InvalidParams,
                        "unexpected tool launch",
                    ));
                }
                if let Some(why) = &refusal {
                    return Err(RpcError::new(ErrorCode::ToolsMissing, why));
                }
            }
            world.run(run).map(|info| json!(info))
        });
    }

    /// Records each `method` call, then closes its connection unanswered.
    pub fn hang_up(&self, method: Method) {
        self.set(method, Reply::Hangup);
    }

    /// Holds each `method` call (only terminal `name`'s, given one) unanswered until [`Server::release`] or [`World::release`]; other calls go on.
    pub fn hold(&self, method: Method, name: Option<&str>) {
        self.with(|world| world.hold(method, name));
    }

    /// Lets the calls [`Server::hold`] or [`World::hold`] held for `method` and `name` go on.
    pub fn release(&self, method: Method, name: Option<&str>) {
        self.with(|world| world.release(method, name));
    }

    /// Runs `f` on the server's [`World`], as no call is answered; a held `wait` or live `screen.watch` sees what it changed.
    pub fn with<R>(&self, f: impl FnOnce(&mut World) -> R) -> R {
        edit(&self.hub, |book| f(&mut book.world))
    }

    /// A handle on its [`World`] for another thread.
    #[must_use]
    pub fn shared(&self) -> Shared {
        Shared(Arc::clone(&self.hub))
    }

    /// Every call so far but `hello`, in order, with its params.
    #[must_use]
    pub fn seen(&self) -> Vec<(Method, Value)> {
        lock(&self.hub).seen.clone()
    }

    /// The connections open now.
    #[must_use]
    pub fn connections(&self) -> usize {
        lock(&self.hub).open
    }

    pub fn restart(&self) {
        edit(&self.hub, |book| {
            book.world.subs.clear();
            for conn in book.conns.drain(..) {
                conn.shutdown(Shutdown::Both).ok();
            }
        });
    }

    /// Stops it as a killed shed: no new connection, its socket removed, each connection closed; returns once all are.
    pub fn stop(&self) {
        edit(&self.hub, |book| book.stopped = true);
        self.restart();
        UnixStream::connect(&self.socket).ok();
        fs::remove_file(&self.socket).ok();
        let mut book = lock(&self.hub);
        while book.open > 0 {
            book = wait(&self.hub, book);
        }
    }

    /// The fake `shed` CLI for a test that shells out to it: it prints what [`Server::on_cli`] gave.
    #[must_use]
    pub fn cli(&self) -> PathBuf {
        self.dir.join("shed")
    }

    /// The CLI run with `args`, or with more words after them, prints `out` and exits `code`; a run nothing answers exits 2.
    pub fn on_cli(&self, args: &[&str], out: &str, code: i32) -> io::Result<()> {
        let key = args.join(" ").bytes().fold(String::new(), |mut key, b| {
            write!(key, "{b:02x}").ok();
            key
        });
        let file = self.dir.join("cli").join(key);
        fs::write(file.with_extension("out"), out)?;
        fs::write(file.with_extension("code"), code.to_string())
    }

    /// Each CLI run's arguments so far, in order.
    #[must_use]
    pub fn cli_runs(&self) -> Vec<String> {
        let log = fs::read_to_string(self.dir.join("cli").join("log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }

    fn set(&self, method: Method, reply: Reply) {
        edit(&self.hub, |book| {
            book.replies.retain(|(m, _)| *m != method);
            book.replies.push((method, reply));
        });
    }
}

impl Shared {
    /// Runs `f` on the server's [`World`], as [`Server::with`] does.
    pub fn with<R>(&self, f: impl FnOnce(&mut World) -> R) -> R {
        edit(&self.0, |book| f(&mut book.world))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
        fs::remove_dir_all(&self.dir).ok();
    }
}

fn flow(state: Life, row: &str) -> Flow<Life> {
    Flow {
        state,
        since: 0,
        row: row.to_owned(),
        stuck: None,
    }
}

impl World {
    pub fn run(&mut self, params: RunParams) -> Result<TerminalInfo, RpcError> {
        let next = self.terminals.len() + 1;
        let name = params.name.unwrap_or_else(|| format!("t{next}"));
        let same = |t: &&TerminalInfo| params.id.as_ref().is_some_and(|id| *id == t.id);
        if let Some(t) = self.terminals.get(&name).filter(same) {
            return Ok(t.clone());
        }
        if let Some(t) = self
            .terminals
            .get(&name)
            .filter(|t| t.live() || !params.replace)
        {
            let data = json!({"id": t.id, "flow": t.flow});
            let state = json!(t.flow.state);
            let refusal = RpcError::new(ErrorCode::NameTaken, format!("{name} is {state}"));
            return Err(refusal.with_data(data));
        }
        self.pids += 1;
        let info = TerminalInfo {
            name: name.clone(),
            id: params.id.unwrap_or_else(|| format!("r{}", self.pids)),
            labels: params.labels,
            cwd: params.cwd,
            cmd: params.cmd,
            keep: params.keep,
            flow: flow(Life::Running, "T4"),
            exit: None,
            pid: Some(self.pids),
            reported: None,
            records: Vec::new(),
            idle_after: params.idle_after,
            resources: None,
            acp: params.acp,
            session: None,
            parent: params.parent,
            mem_max_mb: params.mem_max_mb,
            redacted: false,
            account: params.account,
            auto: false,
            sandboxed: params.sandbox.is_some(),
            source: None,
            cloud: None,
        };
        self.terminals.insert(name.clone(), info.clone());
        self.emit(&name, EventKind::Started);
        Ok(info)
    }

    pub fn terminal(&mut self, name: &str) -> Result<&mut TerminalInfo, RpcError> {
        let gone = || RpcError::new(ErrorCode::NoSuchTerminal, name);
        self.terminals.get_mut(name).ok_or_else(gone)
    }

    pub fn report(&mut self, name: &str, report: Reported) -> Result<TerminalInfo, RpcError> {
        let terminal = self.terminal(name)?;
        terminal.reported = Some(report.clone());
        if terminal.live() {
            terminal.flow = match report.state.as_str() {
                "done" => flow(Life::Done, "T16"),
                "hibernated" => flow(Life::Asleep, "T17"),
                _ => flow(Life::Running, "T20"),
            };
        }
        let info = terminal.clone();
        self.emit(name, EventKind::State(Box::new(report)));
        Ok(info)
    }

    pub fn exit(&mut self, name: &str, code: i32) -> Result<TerminalInfo, RpcError> {
        let code = Some(code);
        self.end(name, code, EventKind::Exited { code })
    }

    pub fn cue(&mut self, name: &str, replies: &[&str]) {
        let replies = replies.iter().map(|r| (*r).to_owned()).collect();
        self.cues.insert(name.to_owned(), replies);
    }

    /// `exec` of exactly `cmd` gives `result`; any other program fails `SPAWN_FAILED`.
    pub fn on_exec(&mut self, cmd: &[&str], result: ExecResult) {
        let cmd: Vec<String> = cmd.iter().map(|c| (*c).to_owned()).collect();
        self.execs.retain(|(c, _)| *c != cmd);
        self.execs.push((cmd, result));
    }

    /// Emits terminal `name`'s event to every live `events` stream whose labels it carries and keeps it; its seq.
    pub fn emit(&mut self, name: &str, kind: EventKind) -> u64 {
        self.seq += 1;
        let terminal = self.terminals.get(name);
        let event = Event {
            seq: self.seq,
            name: name.to_owned(),
            labels: terminal.map(|t| t.labels.clone()).unwrap_or_default(),
            parent: terminal.and_then(|t| t.parent.as_ref().map(|p| p.name.clone())),
            kind,
            replay: false,
        };
        let line = json!(event).to_string();
        self.subs
            .retain_mut(|(labels, w)| !carries(&event, labels) || writeln!(w, "{line}").is_ok());
        self.kept.push(event);
        self.seq
    }

    /// Writes `text` to terminal `name`'s screen, as its program printing it does; `read`, `wait` and `screen.watch` see it.
    pub fn write(&mut self, name: &str, text: &str) {
        self.screens
            .entry(name.to_owned())
            .or_default()
            .push_str(text);
    }

    /// Terminal `name`'s screen so far.
    #[must_use]
    pub fn screen(&self, name: &str) -> &str {
        self.screens.get(name).map_or("", String::as_str)
    }

    /// Makes its ring full and busy: each `reset` it sends loses one more seq.
    pub fn churn(&mut self) {
        self.churn = true;
    }

    pub fn forget(&mut self, lost: u64) -> u64 {
        self.seq += lost;
        self.floor = self.seq;
        self.kept.clear();
        self.floor
    }

    /// Ends every live `events` stream.
    pub fn close_streams(&mut self) {
        for (_, stream) in self.subs.drain(..) {
            stream.shutdown(Shutdown::Both).ok();
        }
    }

    /// Holds each `method` call (only terminal `name`'s, given one) unanswered until [`World::release`] or [`Server::release`]; other calls go on.
    pub fn hold(&mut self, method: Method, name: Option<&str>) {
        self.held.push((method, name.map(str::to_owned)));
    }

    /// Lets the calls [`World::hold`] or [`Server::hold`] held for `method` and `name` go on.
    pub fn release(&mut self, method: Method, name: Option<&str>) {
        let held = (method, name.map(str::to_owned));
        self.held.retain(|h| *h != held);
    }

    fn is_held(&self, method: Method, name: Option<&str>) -> bool {
        self.held
            .iter()
            .any(|(m, n)| *m == method && n.as_deref().is_none_or(|n| Some(n) == name))
    }

    fn end(
        &mut self,
        name: &str,
        exit: Option<i32>,
        kind: EventKind,
    ) -> Result<TerminalInfo, RpcError> {
        let terminal = self.terminal(name)?;
        (terminal.exit, terminal.pid) = (exit, None);
        terminal.flow = flow(Life::Gone, "T26");
        let info = terminal.clone();
        self.emit(name, kind);
        Ok(info)
    }

    fn ls(&self, params: &LsParams) -> Vec<TerminalInfo> {
        let shown = self.terminals.values().filter(|t| {
            let parent = t.parent.as_ref().map(|p| &p.name);
            within(&t.labels, &params.labels)
                && params.parent.as_ref().is_none_or(|p| parent == Some(p))
        });
        shown.cloned().collect()
    }

    fn rm(&mut self, name: &str) -> Result<TerminalInfo, RpcError> {
        if self.terminal(name)?.live() {
            return Err(RpcError::new(ErrorCode::StillRunning, name));
        }
        self.terminal(name).cloned().inspect(|_| {
            self.terminals.remove(name);
        })
    }

    fn send(&mut self, params: &SendParams) -> Result<(), RpcError> {
        let name = params.name.as_str();
        self.terminal(name)?;
        let framed = params.text.strip_prefix('\x1e').unwrap_or_default();
        let prompt = match serde_json::from_str(framed.trim_end()) {
            Ok(Input::Prompt(prompt)) => prompt,
            _ if params.steer => params.text.clone(),
            _ => return Ok(()),
        };
        let working = "working".to_owned();
        self.report(
            name,
            Reported {
                state: working,
                ..Reported::default()
            },
        )?;
        let Some(cue) = self.cues.get_mut(name) else {
            return Ok(());
        };
        let Some(text) = (if cue.len() > 1 {
            cue.pop_front()
        } else {
            cue.front().cloned()
        }) else {
            return Ok(());
        };
        if params.steer {
            let steer = EventKind::Steer {
                prompt: prompt.clone(),
                id: params.id.clone(),
                outcome: SteerOutcome::NewTurn,
                reason: None,
            };
            self.emit(name, steer);
        }
        let agent = Vec::new();
        self.emit(name, EventKind::Turn { prompt, agent });
        let chunk = text.clone();
        self.emit(
            name,
            EventKind::Text {
                text: chunk,
                parent_call: None,
            },
        );
        let stop_reason = "end_turn".to_owned();
        self.emit(name, EventKind::Reply { text, stop_reason });
        let state = "done".to_owned();
        self.report(
            name,
            Reported {
                state,
                ..Reported::default()
            },
        )
        .map(drop)
    }

    fn exec(&self, params: &ExecParams) -> Result<ExecResult, RpcError> {
        let given = self.execs.iter().find(|(cmd, _)| *cmd == params.cmd);
        let failed = || RpcError::new(ErrorCode::SpawnFailed, params.cmd.join(" "));
        given.map(|(_, result)| result.clone()).ok_or_else(failed)
    }

    fn read(&mut self, params: &ReadParams) -> Result<ReadResult, RpcError> {
        self.terminal(&params.name)?;
        let lines: Vec<&str> = self.screen(&params.name).lines().collect();
        let from = lines
            .len()
            .saturating_sub(params.lines.unwrap_or(lines.len()));
        let text = lines.get(from..).unwrap_or_default().join("\n");
        Ok(ReadResult {
            text,
            ..ReadResult::default()
        })
    }

    fn waited(&mut self, params: &WaitParams) -> Result<Option<WaitResult>, RpcError> {
        let output = params.output.as_deref();
        let printed = output.is_some_and(|o| self.screen(&params.name).contains(o));
        let terminal = self.terminal(&params.name)?.clone();
        let reported = terminal.reported.as_ref().map(|r| &r.state);
        let outcome = if printed || reported.is_some_and(|s| params.until.contains(s)) {
            WaitOutcome::Matched
        } else if terminal.live() {
            return Ok(None);
        } else {
            WaitOutcome::Exited
        };
        Ok(Some(WaitResult { outcome, terminal }))
    }

    fn file_read(&self, params: &FileParams) -> Result<Vec<u8>, RpcError> {
        let missing = || RpcError::new(ErrorCode::Io, params.path.display());
        self.files.get(&params.path).cloned().ok_or_else(missing)
    }

    fn file_write(&mut self, params: FileParams) -> Result<(), RpcError> {
        let none = || RpcError::new(ErrorCode::InvalidParams, "file.write needs `data`");
        self.files
            .insert(params.path, params.data.ok_or_else(none)?);
        Ok(())
    }
}

fn within(labels: &BTreeMap<String, String>, wanted: &BTreeMap<String, String>) -> bool {
    wanted.iter().all(|(k, v)| labels.get(k) == Some(v))
}

fn carries(event: &Event, wanted: &BTreeMap<String, String>) -> bool {
    within(&event.labels, wanted)
}

fn params<P: DeserializeOwned>(params: Value) -> Result<P, RpcError> {
    serde_json::from_value(params).map_err(|e| RpcError::new(ErrorCode::InvalidParams, e))
}

fn builtin(method: Method) -> Option<Builtin> {
    let answer: Builtin = match method {
        Method::Run => |w, p| w.run(params(p)?).map(|t| json!(t)),
        Method::Get => |w, p| w.terminal(&params::<Target>(p)?.name).map(|t| json!(t)),
        Method::Ls => |w, p| Ok(json!(w.ls(&params(p)?))),
        Method::Kill => |w, p| {
            let name = params::<Target>(p)?.name;
            w.end(&name, Some(143), EventKind::Killed).map(|t| json!(t))
        },
        Method::Rm => |w, p| w.rm(&params::<Target>(p)?.name).map(|t| json!(t)),
        Method::Send => |w, p| w.send(&params(p)?).map(|()| json!({})),
        Method::Input => |w, p| {
            let SendParams { name, text, .. } = params(p)?;
            w.terminal(&name)?;
            w.write(&name, &text);
            Ok(json!({}))
        },
        Method::Read => |w, p| w.read(&params(p)?).map(|r| json!(r)),
        Method::State => |w, p| {
            let StateParams { name, report } = params(p)?;
            w.report(&name, report).map(|t| json!(t))
        },
        Method::Exec => |w, p| w.exec(&params(p)?).map(|r| json!(r)),
        Method::FileRead => |w, p| w.file_read(&params(p)?).map(|b| json!(b)),
        Method::FileWrite => |w, p| w.file_write(params(p)?).map(|()| json!({})),
        _ => return None,
    };
    Some(answer)
}

fn folder() -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("shed-fake-{n}"));
        match fs::create_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            made => return made.map(|()| dir),
        }
    }
}

fn write_cli(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir.join("cli"))?;
    symlink(CLI, dir.join("shed"))
}

fn lock(hub: &Hub) -> MutexGuard<'_, Book> {
    hub.book.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait<'a>(hub: &'a Hub, book: MutexGuard<'a, Book>) -> MutexGuard<'a, Book> {
    hub.changed
        .wait(book)
        .unwrap_or_else(PoisonError::into_inner)
}

fn edit<R>(hub: &Hub, f: impl FnOnce(&mut Book) -> R) -> R {
    let done = f(&mut lock(hub));
    hub.changed.notify_all();
    done
}

fn serve(stream: UnixStream, hub: &Hub) -> Option<()> {
    let mut writer = stream.try_clone().ok()?;
    let mut lines = BufReader::new(stream).lines();
    while let Some(line) = lines.next() {
        let request: Request = serde_json::from_str(&line.ok()?).ok()?;
        let method = Method::ALL.into_iter().find(|m| m.name() == request.method);
        let given = match method {
            Some(m) => Some(arrive(hub, m, &request.params)),
            None => None,
        };
        let reply = match (method, given) {
            (_, Some(Some(Reply::Hangup))) => return writer.shutdown(Shutdown::Both).ok(),
            (Some(Method::Events), Some(None)) => {
                subscribe(hub, request.id?, request.params, writer)?;
                lines.map_while(Result::ok).for_each(drop);
                return Some(());
            }
            (Some(Method::ScreenWatch), Some(None)) => {
                return watch(hub, request.id?, request.params, writer);
            }
            (Some(m), Some(given)) => reply(hub, m, given, request.params),
            (None, _) | (Some(_), None) => {
                Err(RpcError::new(ErrorCode::MethodNotFound, &request.method))
            }
        };
        hub.changed.notify_all();
        let Some(id) = request.id else { continue };
        let streamed = matches!(
            method,
            Some(Method::Events | Method::ScreenWatch | Method::Attach)
        );
        let (result, items) = match reply {
            Ok(Value::Array(items)) if streamed => (Ok(json!({})), items),
            reply => (reply, Vec::new()),
        };
        let response = match result {
            Ok(value) => Response::ok(id, value),
            Err(error) => Response::err(id, error),
        };
        writeln!(writer, "{}", serde_json::to_string(&response).ok()?).ok()?;
        if streamed {
            for item in items {
                writeln!(writer, "{item}").ok()?;
            }
            return writer.shutdown(Shutdown::Both).ok();
        }
    }
    Some(())
}

fn arrive(hub: &Hub, method: Method, params: &Value) -> Option<Reply> {
    let named = params.get("name").or_else(|| params.get("terminal"));
    let name = named.and_then(Value::as_str);
    let mut book = lock(hub);
    if method != Method::Hello {
        book.seen.push((method, params.clone()));
    }
    while book.world.is_held(method, name) {
        if book.stopped {
            return Some(Reply::Hangup);
        }
        book = wait(hub, book);
    }
    let given = book.replies.iter().find(|(m, _)| *m == method);
    given.map(|(_, reply)| reply.clone())
}

fn subscribe(hub: &Hub, id: Value, raw: Value, mut writer: UnixStream) -> Option<()> {
    let mut book = lock(hub);
    let wanted: EventsParams = match params(raw) {
        Ok(wanted) => wanted,
        Err(e) => {
            let refused = serde_json::to_string(&Response::err(id, e)).ok()?;
            return writeln!(writer, "{refused}").ok();
        }
    };
    writer
        .set_write_timeout(Some(Duration::from_secs(5)))
        .ok()?;
    let world = &mut book.world;
    let mut lines = vec![serde_json::to_string(&Response::ok(id, json!({}))).ok()?];
    if let Some(since) = wanted.since {
        if since < world.floor {
            let reset =
                json!({"jsonrpc": "2.0", "method": "reset", "params": {"seq": world.floor}});
            lines.push(reset.to_string());
            if world.churn {
                world.seq += 1;
                world.floor = world.seq;
            }
        }
        let kept = world.kept.iter();
        let replay = kept.filter(|e| e.seq > since && carries(e, &wanted.labels));
        lines.extend(replay.map(|e| json!(e).to_string()));
    }
    for line in lines {
        writeln!(writer, "{line}").ok()?;
    }
    world.subs.push((wanted.labels, writer));
    Some(())
}

const ROWS: u16 = 24;

fn watch(hub: &Hub, id: Value, raw: Value, mut writer: UnixStream) -> Option<()> {
    let mut book = lock(hub);
    let wanted = params::<WatchParams>(raw);
    let found = wanted.and_then(|w| book.world.terminal(&w.terminal).map(|_| w.terminal));
    let name = match found {
        Ok(name) => name,
        Err(e) => return writeln!(writer, "{}", json!(Response::err(id, e))).ok(),
    };
    writer
        .set_write_timeout(Some(Duration::from_secs(5)))
        .ok()?;
    writeln!(writer, "{}", json!(Response::ok(id, json!({})))).ok()?;
    let (mut shown, mut seq) = (None, 0);
    loop {
        let rows = rows(book.world.screen(&name));
        if shown.as_ref() != Some(&rows) {
            seq += 1;
            let update = update(seq, shown.as_deref(), &rows);
            writeln!(writer, "{}", json!(update)).ok()?;
            shown = Some(rows);
        }
        let running = book.world.terminal(&name).is_ok_and(|t| t.live());
        if !running || book.stopped {
            return writer.shutdown(Shutdown::Both).ok();
        }
        book = wait(hub, book);
    }
}

fn rows(screen: &str) -> Vec<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let from = lines.len().saturating_sub(usize::from(ROWS));
    let shown = lines.get(from..).unwrap_or_default().iter();
    shown.map(|line| (*line).to_owned()).collect()
}

fn update(seq: u64, shown: Option<&[String]>, rows: &[String]) -> ScreenUpdate {
    let run = |text: &String| Run {
        text: text.clone(),
        fg: None,
        bg: None,
        bold: false,
        italic: false,
        underline: false,
        inverse: false,
    };
    let at = |rows: &[String], row: u16| rows.get(usize::from(row)).cloned();
    let changed = (0..ROWS).filter(|&row| shown.is_none_or(|s| at(s, row) != at(rows, row)));
    let lines = changed.map(|row| Line {
        row,
        runs: rows
            .get(usize::from(row))
            .filter(|t| !t.is_empty())
            .map(run)
            .into_iter()
            .collect(),
    });
    let last = u16::try_from(rows.len()).unwrap_or(ROWS).min(ROWS - 1);
    ScreenUpdate {
        seq,
        full: shown.is_none(),
        rows: ROWS,
        cols: 80,
        cursor: [last, 0],
        scrollback: 0,
        lines: lines.collect(),
    }
}

fn waiting(hub: &Hub, raw: Value) -> Result<Value, RpcError> {
    let wanted: WaitParams = params(raw)?;
    let mut book = lock(hub);
    loop {
        if let Some(done) = book.world.waited(&wanted)? {
            return Ok(json!(done));
        }
        if book.stopped {
            return Err(RpcError::new(
                ErrorCode::Internal,
                "the fake server stopped",
            ));
        }
        book = wait(hub, book);
    }
}

fn reply(
    hub: &Hub,
    method: Method,
    given: Option<Reply>,
    params: Value,
) -> Result<Value, RpcError> {
    if given.is_none() && method == Method::Wait {
        return waiting(hub, params);
    }
    let world = &mut lock(hub).world;
    match (given, builtin(method)) {
        (Some(reply), _) => answer(reply, world, params),
        (None, _) if method == Method::Hello => {
            let hello = serde_json::from_value(params).unwrap_or_else(|_| Hello::ours());
            Ok(json!(Hello::answer(&hello)))
        }
        (None, Some(builtin)) => builtin(world, params),
        (None, None) => Err(RpcError::new(ErrorCode::MethodNotFound, method.name())),
    }
}

fn answer(reply: Reply, world: &mut World, params: Value) -> Result<Value, RpcError> {
    match reply {
        Reply::Given(given) => given,
        Reply::Handled(handler) => handler(world, params),
        Reply::Hangup => Err(RpcError::new(ErrorCode::Internal, "hung up")),
    }
}
