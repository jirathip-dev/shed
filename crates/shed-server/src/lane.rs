pub(crate) mod order;
pub mod sessions;
pub mod transcript;
pub(crate) mod writer;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value};
use shed_accounts::{Store, choice, env::Injected, session};
use shed_core::proctree::{self, ProcessInfo, ProcessTable as _};
pub use shed_proto::Policy;
use shed_proto::{
    Account, AccountsParams, AcpSession, AcpUsage, ApprovalOption, Capabilities, ErrorCode,
    EventKind, Input, Method, Phase, Provider, Reported, RpcError, Setting, StateParams, Tokens,
    TurnTime, Usage,
};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWriteExt as _, BufReader};
use tokio::process::Child;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use transcript::{Preview, clean};
use writer::{Out, Writer};

use crate::Error;
use crate::drivers::{acp, stream};
use order::Order;
use shed_client::Conn;

/// The states only an ACP lane reports, beside `working`, `done` and `error`.
pub const LANE_STATES: [&str; 4] = ["running", "waiting-approval", "rate-limited", "hibernated"];

pub(crate) const AUTH: &str = "auth: ";
pub(crate) const GO_ON: &str = "Your account hit its usage limit, so shed moved this session to another account. \
                     Go on where you left off.";

const MOVED: &str = "The owner moved this session to another account, so shed stopped your turn. \
                     Go on where you left off.";

/// Where the bridge of terminal `name` lends its PTY's master to a server on `socket` that starts again.
#[must_use]
pub fn pty_socket(socket: &Path, name: &str) -> PathBuf {
    socket.with_file_name(format!("pty-{name}.sock"))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Heard {
    Session {
        model: Option<String>,
        models: Option<Vec<[String; 2]>>,
        commands: Option<Vec<[String; 3]>>,
    },
    Ready,
    Prompted,
    Text {
        text: String,
        #[serde(default)]
        parent: Option<String>,
    },
    Tool(Tool),
    Plan {
        entries: Vec<Value>,
        #[serde(default)]
        parent: Option<String>,
    },
    Mode(String),
    Effort(String),
    Usage(Option<AcpUsage>),
    Quota(Usage),
    Limit(Option<String>),
    Ask(Ask),
    TurnEnd {
        stop: String,
        error: Option<String>,
        meta: Option<Map<String, Value>>,
    },
    Skipped(String),
    Note(String),
}

#[derive(Deserialize)]
pub(crate) struct Tool {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub locations: Vec<PathBuf>,
    pub raw_input: Option<Value>,
    #[serde(default)]
    pub parent: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Ask {
    pub id: String,
    pub title: Option<String>,
    pub tool_call: String,
    pub options: Vec<ApprovalOption>,
    pub call: Option<Value>,
    #[serde(default)]
    pub parent: Option<String>,
}

pub(crate) enum Stop {
    No,
    Yes,
}

pub(crate) struct Switch {
    to: String,
    deliver: Option<Input>,
    why: &'static str,
}

#[derive(Default)]
pub(crate) struct Start {
    pub session: String,
    pub resumed: bool,
    pub deliver: Option<Input>,
}

pub(crate) struct Opened {
    pub id: String,
    pub resumable: bool,
    pub mcp: Vec<Value>,
    pub session: Heard,
    pub capabilities: Capabilities,
    pub pid: Option<i32>,
    pub stirred: Arc<AtomicBool>,
}

pub(crate) trait Driver {
    const NAME: &'static str;
    async fn open(&mut self, cwd: &Path, start: &Start) -> Result<Opened, String>;
    async fn heard(&mut self) -> Option<Heard>;
    fn gone(&self) -> impl Future<Output = ()> + 'static;
    fn prompt(&mut self, text: &str, files: &[PathBuf]) -> Result<(), String>;
    fn cancel(&mut self) -> Result<Stop, String>;
    fn model(&mut self, model: &str) -> Result<Stop, String>;
    fn effort(&mut self, effort: &str) -> Result<(), String>;
    fn approve(&mut self, request: &str, option: Option<&str>) -> Result<(), String>;
    fn forget(&mut self);
}

#[derive(Default)]
pub(crate) struct Judge {
    pub(crate) cmd: Vec<String>,
    pub(crate) secs: Option<u64>,
    pub(crate) labels: BTreeMap<String, String>,
    pub(crate) name: String,
    pub(crate) cwd: PathBuf,
}

#[derive(Deserialize)]
struct Verdict {
    decision: Decision,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Decision {
    Allow,
    Deny,
}

impl Judge {
    fn of(run: &shed_proto::RunParams, name: &str, cwd: &Path) -> Self {
        Self {
            cmd: run.judge.clone(),
            secs: run.judge_secs,
            labels: run.labels.clone(),
            name: name.to_owned(),
            cwd: cwd.to_owned(),
        }
    }

    async fn verdict(&self, ask: &Ask) -> Verdict {
        self.run(ask).await.unwrap_or_else(|reason| Verdict {
            decision: Decision::Deny,
            reason,
        })
    }

    async fn run(&self, ask: &Ask) -> Result<Verdict, String> {
        let request = serde_json::json!({"name": self.name, "labels": self.labels, "cwd": self.cwd,
            "tool_call": ask.call, "options": ask.options});
        let secs = self.secs.unwrap_or(30);
        let timeout = Duration::from_secs(secs);
        let env = BTreeMap::new();
        let ran = shed_core::runner::exec(
            &self.cmd,
            &self.cwd,
            &env,
            request.to_string().into_bytes(),
            timeout,
            1 << 16,
        );
        let (status, out, _) = ran.await.map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut => format!("the judge took over {secs} s"),
            _ => format!("the judge did not run: {e}"),
        })?;
        if !status.success() {
            return Err(format!("the judge failed: {status}"));
        }
        serde_json::from_slice(&out)
            .map_err(|e| format!("the judge's answer is not a verdict: {e}"))
    }
}

pub(crate) struct Lane {
    out: UnboundedSender<Out>,
    policy: Policy,
    pub(crate) judge: Judge,
    turns: usize,
    prompted: bool,
    awaits: Option<Phase>,
    asks: VecDeque<(String, Vec<ApprovalOption>)>,
    titles: BTreeMap<String, (String, Option<String>)>,
    reply: String,
    rules: Provider,
    heard: Instant,
    stirred: Arc<AtomicBool>,
    idle: Duration,
    last: (String, Option<String>),
    shown: AcpSession,
    tokens: Option<(Tokens, Tokens)>,
    timing: Option<(tokio::time::Instant, TurnTime)>,
    rated: (u64, u64),
    pid: Option<i32>,
    own: BTreeSet<i32>,
    seen: BTreeSet<i32>,
    open: Vec<String>,
    ended: Option<String>,
    child: Option<String>,
    restart: bool,
    relaunch: Option<Setting>,
    resumable: bool,
    sleep_after: Option<Duration>,
    hibernate_set: Option<String>,
    auto: Option<(String, PathBuf)>,
    switch: Option<Switch>,
    attached: Vec<PathBuf>,
}

impl Lane {
    pub(crate) fn new(
        out: UnboundedSender<Out>,
        policy: Policy,
        rules: Provider,
        idle: Duration,
    ) -> Self {
        Self {
            out,
            policy,
            judge: Judge::default(),
            turns: 0,
            prompted: false,
            awaits: None,
            asks: VecDeque::new(),
            titles: BTreeMap::new(),
            reply: String::new(),
            rules,
            heard: shed_core::clock::tokio_now(),
            stirred: Arc::default(),
            idle,
            last: ("idle".to_owned(), None),
            shown: AcpSession::default(),
            tokens: None,
            timing: None,
            rated: (0, 0),
            pid: None,
            own: BTreeSet::new(),
            seen: BTreeSet::new(),
            open: Vec::new(),
            ended: None,
            child: None,
            restart: false,
            relaunch: None,
            resumable: false,
            sleep_after: None,
            hibernate_set: None,
            auto: None,
            switch: None,
            attached: Vec::new(),
        }
    }

    fn bridged(
        out: UnboundedSender<Out>,
        order: &Order,
        rules: Provider,
        (name, cwd): (&str, &Path),
    ) -> Self {
        let policy = order.run.policy.unwrap_or_default();
        let mut lane = Self::new(out, policy, rules, turn_idle_timeout());
        lane.hibernate_set = if order.run.no_hibernate {
            Some("0".to_owned())
        } else {
            crate::config::hibernate_after()
        };
        lane.judge = Judge::of(&order.run, name, cwd);
        (lane.shown.effort, lane.shown.policy) = (order.run.effort.clone(), Some(policy));
        let account = order.run.account.clone().unwrap_or_default();
        lane.auto = order.auto.then(|| (account, order.socket.clone()));
        lane
    }

    fn send(&self, out: Out) -> Result<(), String> {
        let gone = |_| "the writer task is gone".to_owned();
        self.out.send(out).map_err(gone)
    }

    fn emit(&self, kind: EventKind) {
        self.send(Out::Emit(kind)).ok();
    }

    fn phase(&self, phase: Phase) {
        let at_ms = shed_core::clock::unix_ms();
        self.emit(EventKind::Phase { phase, at_ms });
    }

    fn prompting(&mut self) {
        let awaits = self.awaits.filter(|p| *p == Phase::Ready);
        (self.prompted, self.awaits) = (true, awaits.or(Some(Phase::FirstToken)));
    }

    fn state(&mut self, state: &str, note: Option<String>) {
        self.heard = shed_core::clock::tokio_now();
        if state != "hibernated" {
            self.last = (state.to_owned(), note.clone());
        }
        self.send(Out::State(Reported {
            state: state.to_owned(),
            note,
            ..Reported::default()
        }))
        .ok();
    }

    fn say(&self, line: String) -> Result<(), String> {
        self.send(Out::Say(line))
    }

    fn auth(&self, text: &str) -> Option<String> {
        self.rules.auth_failure(text).map(|l| format!("{AUTH}{l}"))
    }

    fn fail(&mut self, why: String, driver: &mut impl Driver) -> Result<(), String> {
        self.turns = 0;
        let cancelled = self.input(Input::Cancel, driver);
        driver.forget();
        if let Some((_, resets)) = self.rules.limit_hit(&why) {
            self.limited(resets);
            return cancelled;
        }
        let auth = self.auth(&why);
        if auth.is_some() {
            let (text, stop_reason) = (std::mem::take(&mut self.reply), "auth_error".to_owned());
            self.emit(EventKind::Reply { text, stop_reason });
        }
        self.state("error", Some(auth.unwrap_or(why)));
        cancelled
    }

    fn pick(&self, leave: bool) -> Result<String, RpcError> {
        let none = || RpcError::new(ErrorCode::NoAccount, "no auto account with session files");
        let auto = self
            .auto
            .as_ref()
            .filter(|_| !self.rules.session_files.is_empty());
        let (on, socket) = auto.ok_or_else(none)?;
        let io = |e: shed_client::Error| RpcError::new(ErrorCode::Io, e.to_string());
        let params = AccountsParams {
            provider: Some(self.rules.agent.clone()),
            machine: None,
        };
        let all: Vec<Account> = (Conn::connect(socket).map_err(io)?)
            .call(Method::AccountLs, &params)
            .map_err(io)?;
        let leave = leave.then_some(on.as_str());
        choice::pick(&all, leave, shed_core::clock::unix_now())
    }

    fn limited(&mut self, resets: Option<String>) {
        self.state("rate-limited", resets);
        match self.pick(true) {
            Ok(to) => {
                let deliver = Some(Input::Prompt(GO_ON.to_owned()));
                self.switch = Some(Switch {
                    to,
                    deliver,
                    why: "limit",
                });
            }
            Err(e) if e.code == ErrorCode::AccountLimited.code() => {
                self.state("rate-limited", Some(e.message));
            }
            Err(_) => {}
        }
    }

    fn moving(&mut self, to: String) {
        let deliver = if self.last.0 == "rate-limited" {
            Some(GO_ON)
        } else {
            (self.turns > 0).then_some(MOVED)
        };
        let deliver = deliver.map(|text| Input::Prompt(text.to_owned()));
        self.switch = Some(Switch {
            to,
            deliver,
            why: "owner",
        });
    }

    fn switched(
        &mut self,
        sw: &Switch,
        (socket, state): (&Path, &Path),
    ) -> Result<Injected, String> {
        let (store, rules, to) = (Store::beside(state), &self.rules, sw.to.as_str());
        let injected = Injected::for_run(&store, rules, to, &BTreeMap::new());
        let injected = injected.map_err(|e| e.message)?;
        let was = (self.auto.as_ref()).map_or(shed_accounts::store::DEFAULT, |a| a.0.as_str());
        let was = was.to_owned();
        let home = PathBuf::from(crate::config::var("HOME").unwrap_or_default());
        let from = session::folder(&store, rules, &was, &home);
        if let (Some(from), Ok(Some(into))) = (from, store.folder(rules, to)) {
            let copied = session::copy(rules, &self.shown.id, &from, &into);
            copied.map_err(|e| format!("moving the session to {to}: {e}"))?;
        }
        self.auto = Some((to.to_owned(), socket.to_owned()));
        self.last = ("idle".to_owned(), None);
        let (account, why) = (to.to_owned(), sw.why.to_owned());
        self.emit(EventKind::Account {
            account,
            was: Some(was),
            why,
        });
        Ok(injected)
    }

    fn settle(&mut self) {
        if !self.asks.is_empty() || ["error", "rate-limited"].contains(&self.last.0.as_str()) {
            return;
        }
        let tool = (self.open.last()).and_then(|id| self.titles.get(id));
        let (state, note) = match (tool, &self.ended, &self.child) {
            (Some((title, _)), ..) => ("running", Some(title.clone())),
            _ if self.turns > 0 => ("working", None),
            (None, Some(_), Some(child)) => ("running", Some(child.clone())),
            (None, Some(why), None) => ("done", Some(why.clone())),
            (None, None, _) => return,
        };
        if self.last != (state.to_owned(), note.clone()) {
            self.state(state, note);
        }
    }

    fn tree(&mut self) -> Option<(i32, Vec<ProcessInfo>)> {
        let pid = self.pid?;
        let procs = proctree::system().list().ok()?;
        let tree = proctree::tree(&procs, pid, &BTreeSet::new());
        self.seen = tree.iter().map(|p| p.pid).collect();
        Some((pid, tree))
    }

    fn spawned(&mut self) -> Option<String> {
        let (pid, tree) = self.tree()?;
        let new: Vec<_> = (tree.iter())
            .filter(|p| p.pid != pid && !self.own.contains(&p.pid))
            .collect();
        let top = new.iter().find(|p| !new.iter().any(|q| q.pid == p.ppid))?;
        let (cmd, age) = proctree::command(top.pid)?;
        let cmd: String = cmd.chars().take(60).collect();
        Some(format!("running: {cmd} ({}m)", age.as_secs() / 60))
    }

    fn input(&mut self, input: Input, driver: &mut impl Driver) -> Result<(), String> {
        self.clock(false);
        self.heard = shed_core::clock::tokio_now();
        if matches!(input, Input::Prompt(_))
            && self.last.0 == "rate-limited"
            && let Ok(to) = self.pick(false)
            && self.auto.as_ref().is_some_and(|(on, _)| *on != to)
        {
            self.switch = Some(Switch {
                to,
                deliver: Some(input),
                why: "limit",
            });
            return Ok(());
        }
        match input {
            Input::Prompt(text) => {
                self.reply.clear();
                (self.ended, self.child) = (None, None);
                self.open.clear();
                self.own.clone_from(&self.seen);
                self.emit(EventKind::Turn {
                    prompt: text.clone(),
                    agent: self.own.iter().copied().collect(),
                });
                self.state("working", None);
                self.prompting();
                driver.prompt(&text, &std::mem::take(&mut self.attached))?;
                self.turns += 1;
                self.clock(false);
            }
            Input::Approve {
                option: choice,
                request,
            } => {
                let at = match &request {
                    Some(r) => self.asks.iter().position(|a| a.0 == *r),
                    None => (!self.asks.is_empty()).then_some(0),
                };
                let Some((id, options)) = at.and_then(|at| self.asks.remove(at)) else {
                    let which = request.map_or_else(String::new, |r| format!(" {r:?}"));
                    return self.say(format!("shed: no permission request{which} is waiting"));
                };
                let Some(option) = options
                    .iter()
                    .find(|o| o.id == choice)
                    .or_else(|| options.iter().find(|o| o.kind == choice))
                    .map(|o| o.id.clone())
                else {
                    let ids: Vec<&str> = options.iter().map(|o| o.id.as_str()).collect();
                    let ids = ids.join(", ");
                    self.asks.insert(at.unwrap_or(0), (id, options));
                    return self.say(format!("shed: no option {choice:?}; one of {ids}"));
                };
                driver.approve(&id, Some(&option))?;
                self.emit(EventKind::Approved {
                    option,
                    by: None,
                    decision: None,
                    reason: None,
                });
                self.settle();
            }
            Input::Cancel => {
                if let Stop::Yes = driver.cancel()? {
                    self.restart = true;
                }
                if self.restart && self.turns > 0 {
                    self.turns = 0;
                    for id in std::mem::take(&mut self.open) {
                        let (title, kind) = self.titles.get(&id).cloned().unwrap_or_default();
                        let (status, locations, raw_input) =
                            ("failed".to_owned(), Vec::new(), None);
                        let call = EventKind::ToolCall {
                            id,
                            title,
                            status,
                            kind,
                            locations,
                            raw_input,
                            parent_call: None,
                        };
                        self.emit(call);
                    }
                    let text = std::mem::take(&mut self.reply);
                    let stop_reason = "cancelled".to_owned();
                    self.emit(EventKind::Reply { text, stop_reason });
                    (self.ended, self.child) = (Some("cancelled".to_owned()), None);
                    self.settle();
                }
                self.asks.clear();
            }
            Input::Attach(files) => self.attached = files,
            Input::Name(name) => return self.send(Out::Name(name)),
            Input::Account(to) => self.moving(to),
            Input::Set { to, restart } => return self.set(to, restart, driver),
            Input::Model(model) => {
                if let Stop::Yes = driver.model(&model)? {
                    self.restart = true;
                    return self.set_model(model);
                }
            }
        }
        Ok(())
    }

    async fn hear(&mut self, heard: Heard, driver: &mut impl Driver) -> Result<(), String> {
        self.clock(false);
        if matches!(
            heard,
            Heard::Text { .. } | Heard::Tool(_) | Heard::Plan { .. }
        ) && self.awaits == Some(Phase::FirstToken)
        {
            self.awaits = None;
            self.phase(Phase::FirstToken);
        }
        match heard {
            Heard::Text { text, parent: None } => {
                self.reply.push_str(&text);
                self.emit(EventKind::Text {
                    text,
                    parent_call: None,
                });
                if self.turns > 0 && self.auth(&self.reply).is_some() {
                    return self.fail(self.reply.clone(), driver);
                }
            }
            Heard::Text { text, parent } => self.emit(EventKind::Text {
                text,
                parent_call: parent,
            }),
            Heard::Tool(tool) => self.tool(tool),
            Heard::Plan { entries, parent } => self.emit(EventKind::Plan {
                entries,
                parent_call: parent,
            }),
            Heard::Mode(mode) => self.emit(EventKind::Mode { mode }),
            Heard::Effort(effort) => {
                (self.shown.effort, self.shown.effort_live) = (Some(effort), true);
                self.emit(EventKind::Session(Box::new(self.shown.clone())));
            }
            Heard::Session {
                model,
                models,
                commands,
            } => return self.session(model, models, commands),
            Heard::Usage(usage) => {
                self.shown.usage = usage;
                self.show_usage();
            }
            Heard::Quota(usage) => self.emit(EventKind::Quota(usage)),
            Heard::Limit(resets) => self.limited(resets),
            Heard::Ask(ask) => return self.ask(ask, driver).await,
            Heard::TurnEnd { stop, error, meta } => {
                self.turns = self.turns.saturating_sub(1);
                self.awaits = self.awaits.filter(|p| *p == Phase::Ready);
                match error {
                    Some(why) => return self.fail(why, driver),
                    None => self.turn_end(stop, meta.as_ref()),
                }
            }
            Heard::Skipped(why) => {
                return self.say(clean(&format!("shed: skipped a session/update: {why}")));
            }
            Heard::Note(line) => return self.say(line),
            Heard::Ready if self.awaits == Some(Phase::Ready) => {
                self.awaits = (self.turns > 0).then_some(Phase::FirstToken);
                self.phase(Phase::Ready);
            }
            Heard::Prompted => self.phase(Phase::Prompted),
            Heard::Ready => {}
        }
        Ok(())
    }

    fn turn_end(&mut self, stop_reason: String, meta: Option<&Map<String, Value>>) {
        let text = std::mem::take(&mut self.reply);
        let limited = self.rules.limit_hit(&text).map(|(_, at)| at);
        let stop = stop_reason.clone();
        let tokens = meta.and_then(|m| self.rules.tokens(m));
        if let Some(turn) = tokens {
            let total = self.tokens.map_or(turn, |(_, t)| t.plus(turn));
            self.tokens = Some((turn, total));
            self.show_usage();
        }
        self.count_turn(tokens.map(|t| t.output));
        self.emit(EventKind::Reply { text, stop_reason });
        if let Some(resets) = limited {
            self.limited(resets);
        } else {
            (self.ended, self.child) = (Some(stop), self.spawned());
            self.settle();
        }
    }

    fn clock(&mut self, waiting: bool) {
        if self.turns == 0 {
            self.timing = None;
            return;
        }
        let now = shed_core::clock::tokio_now();
        let (since, time) = self.timing.get_or_insert((now, TurnTime::default()));
        let ms = u64::try_from(now.saturating_duration_since(*since).as_millis());
        *since = now;
        let spent = if waiting || !self.asks.is_empty() || self.last.0 == "rate-limited" {
            &mut time.waiting_ms
        } else if self.open.is_empty() {
            &mut time.generating_ms
        } else {
            &mut time.tools_ms
        };
        *spent = spent.saturating_add(ms.unwrap_or(u64::MAX));
    }

    fn count_turn(&mut self, output: Option<u64>) {
        let Some((_, mut turn)) = self.timing.take() else {
            return;
        };
        let rate = |(out, ms): (u64, u64)| out.saturating_mul(1000).checked_div(ms);
        turn.output_rate = output.and_then(|out| rate((out, turn.generating_ms)));
        if let Some(out) = output.filter(|_| turn.generating_ms > 0) {
            let (o, ms) = self.rated;
            self.rated = (o.saturating_add(out), ms.saturating_add(turn.generating_ms));
        }
        let stats = self.shown.stats.get_or_insert_default();
        let total = &mut stats.total;
        total.generating_ms = total.generating_ms.saturating_add(turn.generating_ms);
        total.tools_ms = total.tools_ms.saturating_add(turn.tools_ms);
        total.waiting_ms = total.waiting_ms.saturating_add(turn.waiting_ms);
        total.output_rate = rate(self.rated);
        (stats.turns, stats.turn) = (stats.turns.saturating_add(1), turn);
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
    }

    fn tool(&mut self, tool: Tool) {
        let id = tool.id;
        let (title, kind) = (self.titles.get(&id).cloned()).unwrap_or((id.clone(), None));
        let title = tool.title.unwrap_or(title);
        let kind = tool.kind.or(kind);
        self.titles
            .insert(id.clone(), (title.clone(), kind.clone()));
        let given = tool.status.is_some();
        let status = tool.status.unwrap_or_else(|| "pending".to_owned());
        if given {
            self.open.retain(|o| *o != id);
            if ["pending", "in_progress"].contains(&status.as_str()) {
                self.open.push(id.clone());
            }
        }
        let raw_input = tool.raw_input.filter(|v| v.to_string().len() <= 4096);
        self.emit(EventKind::ToolCall {
            id,
            title,
            status,
            kind,
            locations: tool.locations,
            raw_input,
            parent_call: tool.parent,
        });
        if given {
            self.settle();
        }
    }

    fn session(
        &mut self,
        model: Option<String>,
        models: Option<Vec<[String; 2]>>,
        commands: Option<Vec<[String; 3]>>,
    ) -> Result<(), String> {
        if let Some(commands) = commands {
            if commands == self.shown.commands {
                return Ok(());
            }
            let compact = commands.iter().any(|[name, ..]| name == "compact");
            self.shown.capabilities.compact = Some(compact);
            self.shown.commands = commands;
        }
        if let Some(models) = models {
            (self.shown.model, self.shown.models) = (model, models);
        }
        let shown = EventKind::Session(Box::new(self.shown.clone()));
        self.send(Out::Emit(shown))
    }

    fn set_model(&mut self, model: String) -> Result<(), String> {
        let models = Some(self.shown.models.clone());
        self.session(Some(model), models, None)
    }

    fn set(&mut self, to: Setting, restart: bool, driver: &mut impl Driver) -> Result<(), String> {
        if to.policy == Some(Policy::Judge) && self.judge.cmd.is_empty() {
            return self.say("shed: policy judge needs a judge command".to_owned());
        }
        if restart && !self.resumable {
            return self.say(
                "shed: the agent cannot load a session (capability resume), so shed does not restart it".to_owned(),
            );
        }
        if restart {
            (self.relaunch, self.restart) = (Some(to), true);
            return Ok(());
        }
        if let Some(policy) = to.policy {
            (self.policy, self.shown.policy) = (policy, Some(policy));
        }
        let changed = |e: &String| self.shown.effort_live && self.shown.effort.as_ref() != Some(e);
        if let Some(effort) = to.effort.filter(changed) {
            driver.effort(&effort)?;
        }
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
        Ok(())
    }

    fn relaunched(&mut self, to: Setting, cmd: &mut Vec<String>) {
        let was = Setting {
            effort: self.shown.effort.clone(),
            policy: self.shown.policy,
        };
        let stream = self.shown.driver == stream::Agent::NAME;
        match crate::drivers::setting::relaunch(cmd, &self.rules, stream, (&was, &to)) {
            Ok(new) => *cmd = new,
            Err(why) => {
                self.say(format!("shed: no restart: {why}")).ok();
                return;
            }
        }
        self.shown.effort = to.effort.or(was.effort);
        if let Some(policy) = to.policy {
            (self.policy, self.shown.policy) = (policy, Some(policy));
        }
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
    }

    fn show_usage(&mut self) {
        if let Some(usage) = &mut self.shown.usage {
            (usage.turn, usage.total) = (self.tokens.map(|t| t.0), self.tokens.map(|t| t.1));
            let usage = usage.clone();
            self.emit(EventKind::Usage(usage));
        }
    }

    async fn ask(&mut self, ask: Ask, driver: &mut impl Driver) -> Result<(), String> {
        let tool = (ask.title.clone())
            .or_else(|| (self.titles.get(&ask.tool_call)).map(|t| t.0.clone()))
            .unwrap_or_else(|| "tool".to_owned());
        self.emit(EventKind::ApprovalRequest {
            id: ask.id.clone(),
            tool: tool.clone(),
            options: ask.options.clone(),
            call: ask.call.clone(),
            parent_call: ask.parent.clone(),
        });
        let (allow, judged) = match self.policy {
            Policy::Ask => {
                self.asks.push_back((ask.id, ask.options));
                self.state("waiting-approval", Some(tool));
                return Ok(());
            }
            Policy::Allow => (true, None),
            Policy::Deny => (false, None),
            Policy::Judge => {
                let verdict = self.judge.verdict(&ask).await;
                self.clock(true);
                (verdict.decision == Decision::Allow, Some(verdict.reason))
            }
        };
        let kinds = if allow {
            ["allow_once", "allow_always"]
        } else {
            ["reject_once", "reject_always"]
        };
        let pick = kinds
            .iter()
            .find_map(|k| ask.options.iter().find(|o| o.kind == *k));
        let option = pick.map(|o| o.id.clone());
        driver.approve(&ask.id, option.as_deref())?;
        if option.is_some() || judged.is_some() {
            self.emit(EventKind::Approved {
                option: option.unwrap_or_default(),
                by: judged.is_some().then(|| "judge".to_owned()),
                decision: (judged.is_some())
                    .then(|| (if allow { "allow" } else { "deny" }).to_owned()),
                reason: judged,
            });
        }
        Ok(())
    }

    async fn asleep(&mut self, inputs: &mut UnboundedReceiver<Input>) -> Option<Input> {
        if std::mem::take(&mut self.restart) {
            let after = self.sleep_after.unwrap_or(Duration::MAX);
            if let Ok(input) = tokio::time::timeout(after, inputs.recv()).await {
                return input;
            }
        }
        self.state("hibernated", None);
        inputs.recv().await
    }

    pub(crate) async fn drive<D: Driver>(
        &mut self,
        driver: &mut D,
        inputs: &mut UnboundedReceiver<Input>,
        cwd: &Path,
        start: Start,
    ) -> Result<bool, String> {
        let acp = D::NAME == acp::Acp::NAME;
        if acp {
            self.phase(Phase::Spawned);
        }
        let opened = driver.open(cwd, &start).await?;
        self.phase(if acp { Phase::Ready } else { Phase::Spawned });
        self.awaits = (!acp).then_some(Phase::Ready);
        (self.pid, self.stirred) = (opened.pid, opened.stirred);
        (self.resumable, self.shown.policy_live) = (opened.resumable, acp);
        self.send(Out::Session(opened.id.clone(), start.resumed))?;
        let api = |v: &str| crate::config::var(v).is_some_and(|v| !v.is_empty());
        self.shown.cache_lifetime = self.rules.cache_lifetime(api);
        (self.shown.id, self.shown.mcp_servers) = (opened.id, opened.mcp);
        D::NAME.clone_into(&mut self.shown.driver);
        self.shown.capabilities = opened.capabilities.over(self.rules.capabilities);
        self.hear(opened.session, driver).await?;
        (self.ended, self.child) = (None, None);
        self.tree();
        let ready = format!("shed: ACP session ready ({}); send a prompt", self.shown.id);
        self.say(ready)?;
        if let Some(input) = start.deliver {
            if !matches!(input, Input::Prompt(_)) {
                let (state, note) = self.last.clone();
                self.state(&state, note);
            }
            self.input(input, driver)?;
        }
        let set = self.hibernate_set.clone();
        self.sleep_after =
            hibernate_after(set, self.shown.cache_lifetime).filter(|_| opened.resumable);
        let (mut typing, mut polled) = (true, shed_core::clock::tokio_now());
        let gone = driver.gone();
        tokio::pin!(gone);
        loop {
            let owner = self.switch.as_ref().is_some_and(|s| s.why == "owner");
            if owner && self.turns > 0 && self.open.is_empty() {
                self.turns = 0;
                let text = std::mem::take(&mut self.reply);
                let stop_reason = "cancelled".to_owned();
                self.emit(EventKind::Reply { text, stop_reason });
            }
            if (self.restart || self.switch.is_some()) && self.turns == 0 {
                return Ok(true);
            }
            tokio::select! {
                biased;
                heard = driver.heard() => match heard {
                    Some(heard) => self.hear(heard, driver).await?,
                    None => return Ok(false),
                },
                input = inputs.recv(), if typing => match input {
                    Some(input) => self.input(input, driver)?,
                    None => typing = false,
                },
                () = &mut gone => return Ok(false),
                () = tokio::time::sleep(Duration::from_millis(100)) => {
                    if self.stirred.swap(false, Ordering::Relaxed) {
                        self.heard = shed_core::clock::tokio_now();
                    }
                    if self.ended.is_some() && polled.elapsed() >= Duration::from_secs(5) {
                        (self.child, polled) = (self.spawned(), shed_core::clock::tokio_now());
                        self.settle();
                    }
                    let quiet = self.heard.elapsed();
                    if !self.asks.is_empty() {
                    } else if self.turns > 0 && self.open.is_empty() && quiet >= self.idle {
                        self.fail("no response".to_owned(), driver)?;
                    } else if self.turns == 0 && typing && (start.resumed || self.prompted)
                        && ["done", "idle"].contains(&self.last.0.as_str())
                        && self.sleep_after.is_some_and(|d| quiet >= d)
                    {
                        return Ok(true);
                    }
                }
            }
        }
    }
}

pub(crate) fn turn_idle_timeout() -> Duration {
    let secs =
        crate::config::var("SHED_TURN_IDLE_TIMEOUT").map_or(1800, |s| s.parse().unwrap_or(1800));
    Duration::from_secs(secs)
}

fn hibernate_after(set: Option<String>, cache_lifetime: Option<u64>) -> Option<Duration> {
    let fits = cache_lifetime.map_or(600, |c| c.min(600));
    let secs = set.map_or(fits, |s| s.parse().unwrap_or(600));
    (secs > 0).then(|| Duration::from_secs(secs))
}

pub fn bridge(cmd: &[String], cwd: &Path) -> Result<i32, Error> {
    let taken = Order::take(io::stderr());
    rustix::stdio::dup2_stderr(io::stdin()).map_err(io::Error::from)?;
    let (pty, order) = taken?;
    let name = crate::config::var("SHED").ok_or_else(|| Error::Acp("$SHED is unset".to_owned()))?;
    let agent = order.run.acp.as_deref().unwrap_or_default();
    let catalog = crate::providers::Catalog::load(&order.providers).0;
    let rules = catalog.by_id(agent).cloned().unwrap_or_default();
    let launch = match &order.driver {
        order::Driver::Stream => {
            Launch::Stream(Box::new(stream::Launch::new(cmd, rules.clone(), &order)?))
        }
        order::Driver::Acp { .. } => Launch::Acp(Box::new(acp::Launch::new(&order)?)),
    };
    let result = run(cmd, cwd, (pty, &order), (&name, launch, rules));
    if let (Err(e), Ok(mut server)) = (&result, Conn::connect(&order.socket)) {
        let report = Reported {
            state: "error".to_owned(),
            note: Some(e.to_string()),
            ..Reported::default()
        };
        let _: Option<serde_json::Value> = server
            .call(Method::State, &StateParams { name, report })
            .ok();
    }
    result
}

pub(crate) fn stop(mut child: Child) {
    if let Some(pid) = child.id().and_then(|p| i32::try_from(p).ok()) {
        let table = proctree::system();
        let reap = || drop(child.try_wait());
        proctree::kill_tree(&table, pid, Duration::from_secs(2), reap);
    }
}

pub(crate) fn echo(stderr: impl AsyncRead + Send + Unpin + 'static, stirred: Arc<AtomicBool>) {
    tokio::spawn(async move {
        let (mut from, mut to, mut line) =
            (BufReader::new(stderr), tokio::io::stderr(), Vec::new());
        while from.read_until(b'\n', &mut line).await.is_ok_and(|n| n > 0) {
            stirred.store(true, Ordering::Relaxed);
            to.write_all(&line).await.ok();
            line.clear();
        }
    });
}

enum Launch {
    Acp(Box<acp::Launch>),
    Stream(Box<stream::Launch>),
}

impl Launch {
    fn cmd<'a>(&'a mut self, acp: &'a mut Vec<String>) -> &'a mut Vec<String> {
        match self {
            Self::Acp(_) => acp,
            Self::Stream(launch) => &mut launch.cmd,
        }
    }

    fn set_account(&mut self, account: Injected) {
        match self {
            Self::Acp(launch) => launch.account = account,
            Self::Stream(launch) => launch.account = account,
        }
    }
}

fn run(
    cmd: &[String],
    cwd: &Path,
    (master, order): (OwnedFd, &Order),
    (name, mut launch, rules): (&str, Launch, Provider),
) -> Result<i32, Error> {
    let (socket, state) = (order.socket.as_path(), order.state.as_path());
    let reported = Arc::default();
    let lent = pty_socket(socket, name);
    writer::lend(master, &lent, Arc::clone(&reported))?;
    let tty = File::options().write(true).open("/dev/tty").ok();
    let tty = tty.filter(|t| rustix::io::ioctl_fionbio(t, true).is_ok());
    let (out, outs) = unbounded_channel();
    let writer = Writer {
        transcript: None,
        state: state.to_owned(),
        record: shed_proto::SessionRecord {
            agent: order.run.acp.clone().unwrap_or_default(),
            cwd: cwd.to_owned(),
            labels: order.run.labels.clone(),
            source: order.source.clone(),
            ..shed_proto::SessionRecord::default()
        },
        tty,
        reported,
        server: None,
        socket: socket.to_owned(),
        name: name.to_owned(),
        preview: Preview::default(),
    };
    let (typed, mut inputs) = unbounded_channel();
    let resume = order.run.resume.clone();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    let writer = runtime.spawn(writer.run(outs));
    runtime.spawn(writer::read_input(typed));
    let mut lane = Lane::bridged(out, order, rules, (name, cwd));
    if let order::Driver::Acp { why: Some(why) } = &order.driver {
        lane.say(format!("shed: on ACP: {why}")).ok();
    }
    let mut cmd = cmd.to_vec();
    let result = runtime.block_on(async move {
        let resumed = resume.is_some();
        let session = resume.unwrap_or_default();
        let mut start = Start {
            session,
            resumed,
            deliver: None,
        };
        loop {
            let (mut child, slept) = match &mut launch {
                Launch::Acp(launch) => {
                    let drive =
                        async |d: &mut acp::Acp| lane.drive(d, &mut inputs, cwd, start).await;
                    acp::run(&cmd, cwd, launch, drive).await?
                }
                Launch::Stream(launch) => {
                    let drive =
                        async |d: &mut stream::Agent| lane.drive(d, &mut inputs, cwd, start).await;
                    stream::run(launch, drive).await?
                }
            };
            if !slept {
                return Ok(child.wait().await?.code().unwrap_or(1));
            }
            stop(child);
            let mut deliver = None;
            if let Some(to) = lane.relaunch.take() {
                lane.restart = false;
                lane.relaunched(to, launch.cmd(&mut cmd));
            } else if lane.switch.is_none() {
                match lane.asleep(&mut inputs).await {
                    Some(Input::Account(to)) => lane.moving(to),
                    Some(input) => deliver = Some(input),
                    None => return Ok(0),
                }
            }
            if let Some(sw) = lane.switch.take() {
                deliver = match lane.switched(&sw, (socket, state)) {
                    Ok(account) => {
                        launch.set_account(account);
                        sw.deliver
                    }
                    Err(why) => {
                        let was = lane.last.0.clone();
                        lane.state(&was, Some(why));
                        None
                    }
                };
            }
            let session = lane.shown.id.clone();
            start = Start {
                session,
                resumed: true,
                deliver,
            };
        }
    });
    runtime.block_on(writer).ok();
    runtime.shutdown_background();
    std::fs::remove_file(lent).ok();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use shed_proto::{AcpStats, Quota};

    enum Step {
        Wait(u64),
        Hear(Heard),
        Type(Input),
        Approved,
    }

    struct Scripted {
        typed: UnboundedSender<Input>,
        turns: VecDeque<Vec<Step>>,
        steps: VecDeque<Step>,
        at: Option<Instant>,
        approved: bool,
    }

    impl Driver for Scripted {
        const NAME: &'static str = "scripted";

        async fn open(&mut self, _: &Path, _: &Start) -> Result<Opened, String> {
            Ok(Opened {
                id: "s".into(),
                resumable: false,
                mcp: Vec::new(),
                session: Heard::Prompted,
                capabilities: Capabilities::default(),
                pid: None,
                stirred: Arc::default(),
            })
        }

        async fn heard(&mut self) -> Option<Heard> {
            loop {
                match self.steps.pop_front() {
                    None if self.turns.is_empty() => return None,
                    None => std::future::pending().await,
                    Some(Step::Wait(secs)) => {
                        let at = *(self.at).get_or_insert(
                            shed_core::clock::tokio_now() + Duration::from_secs(secs),
                        );
                        self.steps.push_front(Step::Wait(secs));
                        tokio::time::sleep_until(at).await;
                        self.steps.pop_front();
                        self.at = None;
                    }
                    Some(Step::Hear(heard)) => return Some(heard),
                    Some(Step::Type(input)) => self.typed.send(input).expect("the lane reads"),
                    Some(Step::Approved) if self.approved => {}
                    Some(Step::Approved) => {
                        self.steps.push_front(Step::Approved);
                        std::future::pending::<()>().await;
                    }
                }
            }
        }

        fn gone(&self) -> impl Future<Output = ()> + 'static {
            std::future::pending()
        }

        fn prompt(&mut self, _: &str, _: &[PathBuf]) -> Result<(), String> {
            self.steps = self.turns.pop_front().expect("a scripted turn").into();
            Ok(())
        }

        fn cancel(&mut self) -> Result<Stop, String> {
            Ok(Stop::No)
        }

        fn model(&mut self, _: &str) -> Result<Stop, String> {
            Ok(Stop::No)
        }

        fn effort(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }

        fn approve(&mut self, _: &str, _: Option<&str>) -> Result<(), String> {
            self.approved = true;
            Ok(())
        }

        fn forget(&mut self) {}
    }

    fn end(output: u64) -> Step {
        let meta = json!({"t": {"i": 10, "r": 0, "w": 0, "o": output}});
        Step::Hear(Heard::TurnEnd {
            stop: "end_turn".into(),
            error: None,
            meta: meta.as_object().cloned(),
        })
    }

    fn tool(status: &str) -> Step {
        Step::Hear(Heard::Tool(Tool {
            id: "call-1".into(),
            title: Some("Write notes.txt".into()),
            kind: Some("edit".into()),
            status: Some(status.into()),
            locations: Vec::new(),
            raw_input: None,
            parent: None,
        }))
    }

    #[tokio::test(start_paused = true)]
    async fn a_scripted_session_counts_its_turns_and_splits_and_rates_their_time() {
        let text = |t: &str| {
            Step::Hear(Heard::Text {
                text: t.into(),
                parent: None,
            })
        };
        let ask = Step::Hear(Heard::Ask(Ask {
            id: "a".into(),
            title: None,
            tool_call: "call-1".into(),
            options: vec![ApprovalOption {
                id: "allow".into(),
                name: "Allow".into(),
                kind: "allow_once".into(),
            }],
            call: None,
            parent: None,
        }));
        let approve = Input::Approve {
            option: "allow".into(),
            request: None,
        };
        let two = vec![
            Step::Wait(1),
            tool("pending"),
            Step::Wait(2),
            ask,
            Step::Wait(3),
            Step::Type(approve),
            Step::Approved,
            Step::Wait(4),
            tool("completed"),
            Step::Wait(1),
            text("wrote notes.txt"),
            end(60),
        ];
        let one = vec![
            Step::Wait(1),
            text("hi"),
            Step::Wait(1),
            text(" there"),
            end(40),
            Step::Type(Input::Prompt("two".into())),
        ];
        let (typed, mut inputs) = unbounded_channel();
        typed.send(Input::Prompt("one".into())).expect("open");
        let mut driver = Scripted {
            typed,
            turns: VecDeque::from([one, two]),
            steps: VecDeque::new(),
            at: None,
            approved: false,
        };
        let quota = Quota {
            path: vec!["t".into()],
            input: "i".into(),
            cache_read: "r".into(),
            cache_write: "w".into(),
            output: "o".into(),
        };
        let rules = Provider {
            quota: Some(quota),
            ..Provider::default()
        };
        let (out, mut outs) = unbounded_channel();
        let mut lane = Lane::new(out, Policy::Ask, rules, Duration::from_hours(1));
        let start = Start::default();
        let ended = lane
            .drive(&mut driver, &mut inputs, Path::new("/"), start)
            .await;
        assert_eq!(ended, Ok(false));
        let mut stats = Vec::new();
        while let Ok(out) = outs.try_recv() {
            if let Out::Emit(EventKind::Session(s)) = out {
                stats.extend(s.stats);
            }
        }
        let time = |generating_ms, tools_ms, waiting_ms, output_rate| TurnTime {
            generating_ms,
            tools_ms,
            waiting_ms,
            output_rate: Some(output_rate),
        };
        let first = time(2000, 0, 0, 20);
        let last = time(2000, 6000, 3000, 30);
        let sheet = |turns, turn, total| AcpStats { turns, turn, total };
        assert_eq!(
            stats,
            [
                sheet(1, first, first),
                sheet(2, last, time(4000, 6000, 3000, 25))
            ]
        );
    }

    #[test]
    fn the_hibernate_delay_fits_a_shorter_cache_and_the_variable_overrides_it() {
        let secs = |set: Option<&str>, cache| {
            hibernate_after(set.map(str::to_owned), cache).map(|d| d.as_secs())
        };
        assert_eq!(secs(None, None), Some(600));
        assert_eq!(secs(None, Some(3600)), Some(600));
        assert_eq!(secs(None, Some(300)), Some(300));
        assert_eq!(secs(Some("2"), Some(300)), Some(2));
        assert_eq!(secs(Some("900"), Some(300)), Some(900));
        assert_eq!(secs(Some("junk"), Some(300)), Some(600));
        assert_eq!(secs(Some("0"), Some(300)), None);
    }
}
