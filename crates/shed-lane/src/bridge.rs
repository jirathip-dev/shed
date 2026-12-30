use super::judge::Judge;
use super::way::Watched;
use super::writer::{Missed, Out, Writer};
use super::{Lane, Start, turn_idle_timeout, writer};
use crate::Error;
use crate::cloud::{self, Syncer, Tell, Vm};
use crate::drivers::{acp, stream};
use shed_accounts::env::Injected;
use shed_client::Conn;
use shed_core::proctree;
use shed_core::runner::{self, Killed, Outlet, Piped, Run};
use shed_host::cloud::{Closed, with_kept};
use shed_host::lane::order::Order;
use shed_host::lane::transcript::Preview;
use shed_host::lane::{order, pty_socket};
use shed_proto::{Input, Method, Provider, Reported, StateParams};
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::ops::ControlFlow;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::net::unix::pipe;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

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
        lane.hibernate_set = if order.run.no_hibernate || order.cloud.is_some() {
            Some("0".to_owned())
        } else {
            shed_host::config::hibernate_after()
        };
        lane.judge = Judge::of(&order.run, name, cwd);
        (lane.shown.effort, lane.shown.policy) = (order.run.effort.clone(), Some(policy));
        lane.shown.takes_questions = order.run.questions;
        let account = order.run.account.clone().unwrap_or_default();
        let auto = order.auto && order.cloud.is_none();
        lane.auto = auto.then(|| (account, order.socket.clone()));
        lane
    }

    pub(super) fn closed(&mut self, ran: Result<i32, Error>, vm: Closed) -> Result<i32, Error> {
        if vm.landed {
            self.send(Out::Kept(None)).ok();
        }
        match (ran, vm.told) {
            (Err(Error::Auth(why)), Some(note)) => Err(Error::Auth(format!("{why}; {note}"))),
            (Err(e), Some(note)) => Err(Error::Acp(format!("{e}; {note}"))),
            (Ok(code), Some(note)) => {
                self.state("error", Some(note));
                Ok(code)
            }
            (ran, None) => ran,
        }
    }
}

pub(super) fn still_kept(e: Error, kept: Option<&str>) -> Error {
    let why = match e {
        e if kept.is_none() => return e,
        Error::Auth(why) => {
            return Error::Auth(with_kept(Some(why), kept).unwrap_or_default());
        }
        Error::Acp(why) => why,
        e => e.to_string(),
    };
    Error::Acp(with_kept(Some(why), kept).unwrap_or_default())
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
    let typed = || -> io::Result<Outlet> { Ok(Box::new(tokio::io::stdin())) };
    bridged(cmd, cwd, taken?, (open_tty(), typed, Killed::default()))
}

/// [`bridge`] as a [`shed_core::runner::Stand`]: `acp-bridge -- CMD...` on a thread of this process.
#[must_use]
pub fn stand(run: Run) -> i32 {
    let none = || io::Error::from(io::ErrorKind::NotFound);
    let ran = || -> Result<i32, Error> {
        let taken = Order::take(run.stderr.ok_or_else(none)?)?;
        let here = shed_core::host::cwd()?;
        let tty = open(&run.line, true).ok_or_else(none)?;
        let typed = || -> io::Result<Outlet> {
            Ok(Box::new(pipe::Receiver::from_owned_fd_unchecked(
                tty.into(),
            )?))
        };
        let cmd: Vec<_> = run
            .args
            .into_iter()
            .skip_while(|a| a != "--")
            .skip(1)
            .collect();
        let writes = open(&run.line, false);
        drop(run.line);
        bridged(&cmd, &here, taken, (writes, typed, run.killed))
    };
    ran().map_or(1, |code| code & 0xff)
}

type Io<F> = (Option<File>, F, Killed);

fn bridged(
    cmd: &[String],
    cwd: &Path,
    (pty, order): (OwnedFd, Order),
    io: Io<impl FnOnce() -> io::Result<Outlet>>,
) -> Result<i32, Error> {
    let name =
        shed_host::config::var("SHED").ok_or_else(|| Error::Acp("$SHED is unset".to_owned()))?;
    let agent = order.run.acp.as_deref().unwrap_or_default();
    let catalog = shed_host::providers::Catalog::load(&order.providers).0;
    let mut rules = catalog.by_id(agent).cloned().unwrap_or_default();
    if order.cloud.is_some() {
        rules = rules.on_vm();
    }
    let launch = match &order.driver {
        order::Driver::Stream => {
            Launch::Stream(Box::new(stream::Launch::new(cmd, rules.clone(), &order)?))
        }
        order::Driver::Acp { .. } => Launch::Acp(Box::new(acp::Launch::new(&order, &rules)?)),
    };
    let result = run(cmd, cwd, (pty, &order), (&name, launch, rules), io);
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

type Started = (Piped, runner::Input, Outlet, Outlet);

pub(crate) fn start(
    cmd: &[String],
    cwd: &Path,
    (account, wrap): (&Injected, &[String]),
) -> Result<Started, String> {
    let (program, args) = cmd.split_first().ok_or("empty agent command")?;
    let mut child = shed_host::lane::launch::agent(program, args, cwd, account, wrap)
        .map_err(|e| format!("{program}: {e}"))?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err("the agent's stdio is not piped".to_owned());
    };
    Ok((child, stdin, stdout, stderr))
}

pub(crate) fn stop(mut child: Piped) {
    if let Some(pid) = child.id().and_then(|p| i32::try_from(p).ok()) {
        let table = proctree::system();
        let reap = || drop(child.try_wait());
        proctree::kill_tree(&table, pid, Duration::from_secs(2), reap);
    }
}

pub(crate) fn echo(stderr: impl AsyncRead + Send + Unpin + 'static, stirred: Arc<AtomicBool>) {
    tokio::spawn(async move {
        let tty = shed_core::host::given().and_then(|h| open(h.tty()?, false));
        let tty = tty.and_then(|t| pipe::Sender::from_owned_fd_unchecked(t.into()).ok());
        let mut to: Box<dyn AsyncWrite + Send + Unpin> = match tty {
            Some(tty) => Box::new(tty),
            None => Box::new(tokio::io::stderr()),
        };
        let (mut from, mut line) = (BufReader::new(stderr), Vec::new());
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

fn open(line: impl AsFd, read: bool) -> Option<File> {
    let path = rustix::termios::ttyname(line, Vec::new()).ok()?;
    let mut how = File::options();
    let tty = how.read(read).write(!read);
    let tty = tty.open(OsStr::from_bytes(path.as_bytes())).ok()?;
    rustix::io::ioctl_fionbio(&tty, true).ok()?;
    Some(tty)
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

fn runtime() -> io::Result<tokio::runtime::Runtime> {
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    shed_core::host::share(&mut runtime)
        .worker_threads(1)
        .enable_all()
        .build()
}

pub(super) fn run(
    cmd: &[String],
    cwd: &Path,
    (master, order): (OwnedFd, &Order),
    (name, mut launch, rules): (&str, Launch, Provider),
    (tty, typing, killed): Io<impl FnOnce() -> io::Result<Outlet>>,
) -> Result<i32, Error> {
    let lent = pty_socket(&order.socket, name);
    let missed = Missed::default();
    let _lent = writer::lend(master, &lent, Arc::clone(&missed.told))?;
    let (out, outs) = unbounded_channel();
    let weak = out.downgrade();
    let tell: Tell = Arc::new(move |said| {
        if let Some(out) = weak.upgrade() {
            out.send(said).ok();
        }
    });
    let syncer = (order.cloud.as_ref()).and_then(|vm| Syncer::new(vm, &tell));
    let writer = make_writer(order, (name, cwd), tty, missed, syncer.clone());
    let (typed, mut inputs) = unbounded_channel();
    let runtime = runtime()?;
    let writer = runtime.spawn(writer.run(outs));
    let input = {
        let _on = runtime.enter();
        typing()?
    };
    runtime.spawn(writer::read_input(input, typed));
    let mut lane = Lane::bridged(out, order, rules, (name, cwd));
    if let order::Driver::Acp { why: Some(why) } = &order.driver {
        lane.say(format!("shed: on ACP: {why}")).ok();
    }
    let mut cmd = cmd.to_vec();
    let work = async move {
        let agent = (&mut launch, &mut cmd);
        let Some(cloud) = &order.cloud else {
            return turns(&mut lane, agent, &mut inputs, (order, cwd), None).await;
        };
        let hold = cloud::hold(cloud);
        let told = (tell, syncer);
        let ran = match Vm::open(cloud, (&lane.rules, agent.1.first()), told).await {
            Ok(vm) => on_vm(&mut lane, agent, &mut inputs, (order, cwd), &vm).await,
            Err(why) => Err(Error::Acp(why)),
        };
        lane.closed(ran, cloud::finish(cloud, hold).await)
    };
    let result = runtime.block_on(async {
        tokio::select! {
            result = work => {
                let kept = writer.await.ok().flatten();
                result.map_err(|e| still_kept(e, kept.as_deref()))
            }
            () = killed.told() => Ok(1),
        }
    });
    runtime.shutdown_background();
    result
}

async fn on_vm(
    lane: &mut Lane,
    agent: (&mut Launch, &mut Vec<String>),
    inputs: &mut UnboundedReceiver<Input>,
    at: (&Order, &Path),
    vm: &Vm,
) -> Result<i32, Error> {
    lane.way = Watched::on(vm.way());
    let ran = tokio::select! {
        ran = turns(lane, agent, inputs, at, Some(vm)) => ran,
        why = vm.lost() => Err(Error::Acp(why)),
    };
    match ran {
        Ok(code) if code != 0 => match vm.cut_off().await {
            Some(why) => Err(Error::Acp(why)),
            None => Ok(code),
        },
        Err(e) => {
            lane.undelivered("the lane ended before the agent said whether it took the message");
            lane.withdraw(None);
            Err(e)
        }
        ran => ran,
    }
}

async fn turns(
    lane: &mut Lane,
    (launch, cmd): (&mut Launch, &mut Vec<String>),
    inputs: &mut UnboundedReceiver<Input>,
    (order, cwd): (&Order, &Path),
    vm: Option<&Vm>,
) -> Result<i32, Error> {
    let resume = order.run.resume.clone();
    let mut start = Start {
        resumed: resume.is_some(),
        session: resume.unwrap_or_default(),
        deliver: None,
    };
    loop {
        let (mut child, slept) = match (&mut *launch, vm) {
            (Launch::Acp(launch), None) => {
                let drive = async |d: &mut acp::Acp| lane.drive(d, inputs, cwd, start).await;
                acp::run(cmd, cwd, launch, drive).await?
            }
            (Launch::Acp(launch), Some(vm)) => {
                let (ssh, env, first) = vm.agent(cmd, &launch.picks).map_err(Error::Acp)?;
                (launch.account, launch.auth, launch.first) = (env, vm.auth(), first);
                let at = vm.workdir();
                let drive = async |d: &mut acp::Acp| lane.drive(d, inputs, at, start).await;
                acp::run(&ssh, vm.local_dir(), launch, drive).await?
            }
            (Launch::Stream(launch), None) => {
                let drive = async |d: &mut stream::Agent| lane.drive(d, inputs, cwd, start).await;
                stream::run(launch, drive).await?
            }
            (Launch::Stream(_), Some(_)) => {
                return Err(Error::Acp("a cloud lane runs over ACP".to_owned()));
            }
        };
        if !slept {
            return Ok(child.wait().await?.code().unwrap_or(1));
        }
        stop(child);
        let mut deliver = None;
        if let Some(to) = lane.relaunch.take() {
            lane.restart = false;
            lane.relaunched(to, launch.cmd(cmd));
            if let Launch::Acp(launch) = &mut *launch {
                launch.restarted(lane.shown.effort.as_ref());
            }
        } else if lane.switch.is_none() {
            match lane.asleep(inputs).await {
                ControlFlow::Continue(Some(Input::Account(to))) => lane.moving(to),
                ControlFlow::Continue(input) => deliver = input,
                ControlFlow::Break(()) => return Ok(0),
            }
        }
        if let Some(sw) = lane.switch.take() {
            let at = (order.socket.as_path(), order.state.as_path());
            deliver = match lane.switched(&sw, at) {
                Ok(account) => {
                    launch.set_account(account);
                    sw.deliver
                }
                Err(why) => {
                    lane.stayed(why);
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
}

fn make_writer(
    order: &Order,
    (name, cwd): (&str, &Path),
    tty: Option<File>,
    missed: Missed,
    syncer: Option<Syncer>,
) -> Writer {
    Writer {
        transcript: None,
        state: order.state.clone(),
        record: session_record(order, cwd),
        tty,
        missed,
        own: None,
        kept: None,
        server: None,
        socket: order.socket.clone(),
        name: name.to_owned(),
        preview: Preview::default(),
        syncer,
    }
}
