use super::judge::Judge;
use super::order::Order;
use super::transcript::Preview;
use super::writer::{Out, Writer};
use super::{Lane, Start, order, pty_socket, turn_idle_timeout, writer};
use crate::Error;
use crate::drivers::{acp, stream};
use shed_accounts::env::Injected;
use shed_client::Conn;
use shed_core::proctree;
use shed_proto::{Input, Method, Provider, Reported, StateParams};
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWriteExt as _, BufReader};
use tokio::process::Child;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

impl Lane {
    pub(super) fn bridged(
        out: UnboundedSender<Out>,
        order: &Order,
        rules: Provider,
        (name, cwd): (&str, &Path),
    ) -> Self {
        let policy = order.run.policy.unwrap_or_default();
        let mut lane = Self::new(out, policy, rules, turn_idle_timeout());
        lane.portable = order.run.portable_from.clone().zip(order.history.clone());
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
}

pub(super) fn hibernate_after(
    set: Option<String>,
    cache_lifetime: Option<u64>,
) -> Option<Duration> {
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
        order::Driver::Acp { .. } => Launch::Acp(Box::new(acp::Launch::new(&order, &rules)?)),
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

pub(super) enum Launch {
    Acp(Box<acp::Launch>),
    Stream(Box<stream::Launch>),
}

impl Launch {
    pub(super) fn cmd<'a>(&'a mut self, acp: &'a mut Vec<String>) -> &'a mut Vec<String> {
        match self {
            Self::Acp(_) => acp,
            Self::Stream(launch) => &mut launch.cmd,
        }
    }

    pub(super) fn set_account(&mut self, account: Injected) {
        match self {
            Self::Acp(launch) => launch.account = account,
            Self::Stream(launch) => launch.account = account,
        }
    }
}

fn session_record(order: &Order, cwd: &Path) -> shed_proto::SessionRecord {
    shed_proto::SessionRecord {
        agent: order.run.acp.clone().unwrap_or_default(),
        cwd: cwd.to_owned(),
        labels: order.run.labels.clone(),
        source: order.source.clone(),
        tools: order.run.tools.clone(),
        no_default_mcp: order.run.no_default_mcp,
        ..shed_proto::SessionRecord::default()
    }
}

fn open_tty() -> Option<File> {
    let path = rustix::termios::ttyname(io::stdout(), Vec::new())
        .or_else(|_| rustix::termios::ttyname(io::stdin(), Vec::new()))
        .ok();
    let tty = path
        .and_then(|p| {
            File::options()
                .write(true)
                .open(OsStr::from_bytes(p.as_bytes()))
                .ok()
        })
        .or_else(|| File::options().write(true).open("/dev/tty").ok())?;
    rustix::io::ioctl_fionbio(&tty, true).ok()?;
    Some(tty)
}

pub(super) fn run(
    cmd: &[String],
    cwd: &Path,
    (master, order): (OwnedFd, &Order),
    (name, mut launch, rules): (&str, Launch, Provider),
) -> Result<i32, Error> {
    let (socket, state) = (order.socket.as_path(), order.state.as_path());
    let reported = Arc::default();
    let lent = pty_socket(socket, name);
    writer::lend(master, &lent, Arc::clone(&reported))?;
    let tty = open_tty();
    let (out, outs) = unbounded_channel();
    let writer = Writer {
        transcript: None,
        state: state.to_owned(),
        record: session_record(order, cwd),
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
