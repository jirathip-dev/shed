mod account;
mod bridge;
mod driver;
mod hear;
mod input;
mod judge;
pub(crate) mod order;
pub mod sessions;
mod setting;
mod stats;
pub mod transcript;
pub(crate) mod writer;

pub use bridge::bridge;
pub(crate) use bridge::{echo, stop};
pub(crate) use driver::{Ask, Driver, Heard, Opened, Start, Stop, Tool};

use account::Switch;
use bridge::hibernate_after;
use judge::Judge;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use shed_core::proctree::{self, ProcessInfo, ProcessTable as _};
pub use shed_proto::Policy;
use shed_proto::{
    AcpSession, ApprovalOption, EventKind, Input, Phase, Provider, Reported, Setting, Tokens,
    TurnTime,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use writer::Out;

use crate::drivers::acp;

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
    auth_checked: usize,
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
            auth_checked: 0,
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

    pub(super) fn heard_now(&mut self) {
        self.stirred.store(false, Ordering::Relaxed);
        self.heard = shed_core::clock::tokio_now();
    }

    fn state(&mut self, state: &str, note: Option<String>) {
        self.heard_now();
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
            self.auth_checked = 0;
            let (text, stop_reason) = (std::mem::take(&mut self.reply), "auth_error".to_owned());
            self.emit(EventKind::Reply { text, stop_reason });
        }
        self.state("error", Some(auth.unwrap_or(why)));
        cancelled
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
        let (gone, timer) = (driver.gone(), tokio::time::sleep(Duration::from_hours(1)));
        let mut armed: Option<Instant> = None;
        tokio::pin!(gone, timer);
        loop {
            if self.switch.as_ref().is_some_and(|s| s.why == "owner")
                && self.turns > 0
                && self.open.is_empty()
            {
                (self.turns, self.auth_checked) = (0, 0);
                let text = std::mem::take(&mut self.reply);
                self.emit(EventKind::Reply {
                    text,
                    stop_reason: "cancelled".to_owned(),
                });
            }
            if (self.restart || self.switch.is_some()) && self.turns == 0 {
                return Ok(true);
            }
            match self.next_wake(polled, typing, start.resumed) {
                Some(t) if armed.is_none_or(|a| t < a) => {
                    timer.as_mut().reset(t);
                    armed = Some(t);
                }
                None => armed = None,
                Some(_) => {}
            }
            tokio::select! {
                biased;
                heard = driver.heard() => match heard {
                    Some(heard) => {
                        if self.stirred.swap(false, Ordering::Relaxed) {
                            self.heard = shed_core::clock::tokio_now();
                        }
                        self.hear(heard, driver).await?;
                    }
                    None => return Ok(false),
                },
                input = inputs.recv(), if typing => match input {
                    Some(input) => self.input(input, driver)?,
                    None => typing = false,
                },
                () = &mut gone => return Ok(false),
                () = &mut timer, if armed.is_some() => {
                    armed = None;
                    if self.stirred.swap(false, Ordering::Relaxed) {
                        self.heard = shed_core::clock::tokio_now();
                    }
                    if self.ended.is_some() && polled.elapsed() >= Duration::from_secs(5) {
                        (self.child, polled) = (self.spawned(), shed_core::clock::tokio_now());
                        self.settle();
                    }
                    let quiet = self.heard.elapsed();
                    if self.asks.is_empty() && self.turns > 0 && self.open.is_empty() && quiet >= self.idle {
                        self.fail("no response".to_owned(), driver)?;
                    } else if self.asks.is_empty() && self.turns == 0 && typing
                        && (start.resumed || self.prompted)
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

#[cfg(test)]
mod tests;
