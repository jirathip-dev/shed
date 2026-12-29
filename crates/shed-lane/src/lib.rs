#![forbid(unsafe_code)]

mod account;
mod bridge;
mod children;
mod cloud;
mod driver;
mod drivers;
mod hear;
mod input;
mod judge;
mod lost;
mod output;
mod providers;
mod question;
mod setting;
mod stats;
mod steer;
mod tools;
mod way;
mod writer;

pub use bridge::{bridge, stand};
pub(crate) use bridge::{echo, stop};
pub(crate) use driver::{Ask, Driver, Failed, Heard, Opened, Start, Stop, Tool};
pub use drivers::acp::close;
pub use tools::config;

use account::Switch;
use bridge::hibernate_after;
use judge::Judge;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use shed_core::clock::{rest_until, tokio_now};
use shed_host::lane::AUTH;
use shed_host::{Error, lock};
use shed_proto::{
    AcpSession, ApprovalOption, ChildProc, EventKind, Input, Phase, Policy, Provider, Reported,
    Setting, Tokens, TurnTime,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use writer::Out;

use crate::drivers::acp;

const MOVED: &str = "The owner moved this session to another account, so shed stopped your turn. \
                     Go on where you left off.";

pub(crate) struct Lane {
    out: UnboundedSender<Out>,
    policy: Policy,
    pub(crate) judge: Judge,
    turns: usize,
    portable: Option<(String, String)>,
    prompted: bool,
    awaits: Option<Phase>,
    asks: VecDeque<(String, Vec<ApprovalOption>, String)>,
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
    children: Vec<ChildProc>,
    told: Vec<ChildProc>,
    restart: bool,
    cancel_by: Option<Instant>,
    relaunch: Option<Setting>,
    resumable: bool,
    sleep_after: Option<Duration>,
    hibernate_set: Option<String>,
    auto: Option<(String, PathBuf)>,
    switch: Option<Switch>,
    attached: Vec<PathBuf>,
    steers: steer::Steers,
    way: way::Watched,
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
            portable: None,
            prompted: false,
            awaits: None,
            asks: VecDeque::new(),
            titles: BTreeMap::new(),
            reply: String::new(),
            auth_checked: 0,
            rules,
            heard: tokio_now(),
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
            children: Vec::new(),
            told: Vec::new(),
            restart: false,
            cancel_by: None,
            relaunch: None,
            resumable: false,
            sleep_after: None,
            hibernate_set: None,
            auto: None,
            switch: None,
            attached: Vec::new(),
            steers: steer::Steers::default(),
            way: way::Watched::default(),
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

    pub(crate) fn heard_now(&mut self) {
        self.stirred.store(false, Ordering::Relaxed);
        self.heard = tokio_now();
    }

    fn state(&mut self, state: &str, note: Option<String>) {
        self.heard_now();
        if state != "hibernated" {
            self.last = (state.to_owned(), note.clone());
        }
        let children = (state == "running").then_some(&self.children);
        self.told = children.cloned().unwrap_or_default();
        self.send(Out::State(Reported {
            state: state.to_owned(),
            note,
            kind: (state == "blocked").then(|| "question".to_owned()),
            children: self.told.clone(),
            ..Reported::default()
        }))
        .ok();
    }

    fn say(&self, line: String) -> Result<(), String> {
        self.send(Out::Say(line))
    }

    fn unopened(&self, failed: Failed) -> Failed {
        let gone = failed.login_gone(&self.rules);
        gone.map_or(failed, |why| Failed {
            why,
            login: true,
            ..Failed::default()
        })
    }

    fn fail(&mut self, failed: Failed, driver: &mut impl Driver) -> Result<(), String> {
        self.cancel_by = None;
        self.turns = 0;
        self.way.let_go();
        self.steers.drop_held();
        self.undelivered("the turn failed before the agent said whether it took the message");
        let cancelled = self.cancel(driver);
        driver.forget();
        let (error, now) = (failed.text(), shed_core::clock::unix_now());
        let auth = failed.login_gone(&self.rules);
        let limit = if failed.reply {
            self.rules.limit_reply(&failed.why, now)
        } else if auth.is_some() {
            None
        } else {
            self.rules.limit_error(&error, now)
        };
        if let Some((_, resets)) = limit {
            self.auth_checked = 0;
            let (text, stop_reason) = (std::mem::take(&mut self.reply), "rate_limited".to_owned());
            self.emit(EventKind::Reply { text, stop_reason });
            self.limited(resets);
            return cancelled;
        }
        if auth.is_some() {
            self.auth_checked = 0;
            let (text, stop_reason) = (std::mem::take(&mut self.reply), "auth_error".to_owned());
            self.emit(EventKind::Reply { text, stop_reason });
        }
        self.state(
            "error",
            Some(auth.map_or(failed.why, |l| format!("{AUTH}{l}"))),
        );
        cancelled
    }

    async fn converse<D: Driver>(
        &mut self,
        driver: &mut D,
        inputs: &mut UnboundedReceiver<Input>,
        cwd: &Path,
        start: Start,
    ) -> Result<bool, Failed> {
        let acp = D::NAME == acp::Acp::NAME;
        if acp {
            self.phase(Phase::Spawned);
        }
        let opened = (driver.open(cwd, &start).await).map_err(|f| self.unopened(f))?;
        if self
            .portable
            .as_ref()
            .is_some_and(|(parent, _)| parent == &opened.id)
        {
            return Err("fresh agent reused the source session ID".to_owned().into());
        }
        self.phase(if acp { Phase::Ready } else { Phase::Spawned });
        self.awaits = (!acp).then_some(Phase::Ready);
        (self.pid, self.stirred) = (opened.pid, opened.stirred);
        (self.resumable, self.shown.policy_live) = (opened.resumable, acp);
        self.send(Out::Session(opened.id.clone(), start.resumed))?;
        let api = |v: &str| shed_host::config::var(v).is_some_and(|v| !v.is_empty());
        self.shown.cache_lifetime = self.rules.cache_lifetime(api);
        (self.shown.id, self.shown.mcp_servers) = (opened.id, opened.mcp);
        D::NAME.clone_into(&mut self.shown.driver);
        self.shown.capabilities = opened.capabilities.over(self.rules.capabilities);
        self.hear(opened.session, driver).await?;
        (self.ended, self.children) = (None, Vec::new());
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
        let (mut typing, mut polled) = (true, tokio_now());
        let (gone, timer) = (driver.gone(), rest_until(polled));
        let mut armed: Option<Instant> = None;
        tokio::pin!(gone, timer);
        loop {
            self.check_cancel();
            self.overdue(driver).await?;
            self.start_later(driver)?;
            if (self.restart || self.switch.is_some()) && self.turns == 0 {
                return Ok(true);
            }
            match self.next_wake(polled, typing, start.resumed) {
                Some(t) if armed.is_none_or(|a| t < a) => {
                    timer.set(rest_until(t));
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
                            self.heard = tokio_now();
                        }
                        self.hear(heard, driver).await?;
                    }
                    None => return Ok(false),
                },
                input = inputs.recv(), if typing && self.cancel_by.is_none() => match input {
                    Some(input) => self.input(input, driver)?,
                    None => typing = false,
                },
                () = &mut gone => return Ok(false),
                health = self.way.turned() => self.way_turned(health, driver)?,
                () = &mut timer, if armed.is_some() => {
                    armed = None;
                    if self.stirred.swap(false, Ordering::Relaxed) {
                        self.heard = tokio_now();
                    }
                    if self.ended.is_some() && tokio_now() - polled >= Duration::from_secs(5) {
                        (self.children, polled) = (self.spawned(), tokio_now());
                        self.settle();
                    }
                    let quiet = tokio_now() - self.heard;
                    if self.awaited() && quiet >= self.idle {
                        self.fail("no response".to_owned().into(), driver)?;
                    } else if !self.waiting() && self.turns == 0 && typing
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
    let secs = shed_host::config::var("SHED_TURN_IDLE_TIMEOUT")
        .map_or(1800, |s| s.parse().unwrap_or(1800));
    Duration::from_secs(secs)
}

#[cfg(test)]
mod fake;
#[cfg(test)]
mod temp;
#[cfg(test)]
mod tests;

#[cfg(test)]
use {shed_core::runner, shed_host::providers::Catalog, temp::temp_dir};
