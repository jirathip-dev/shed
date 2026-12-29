use std::fs;
use std::io::{self, Write as _};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustix::process::{Resource, Rlimit, Signal, getrlimit, setrlimit};
use serde_json::Value;
use shed_core::proctree::ProcessTable as _;
use shed_core::{Terminal, Wake};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::call::blocking;
use crate::dispatch::connection;
use crate::proto::{DoctorCheck, ErrorCode, LONG_VERSION, Provider, RpcError, TerminalInfo};
use crate::registry::{self, Registry};
use crate::{Error, Paths, Shared, handover, links, lock, proctree, runner, stats};

pub(crate) fn watch(registry: &Shared, term: Arc<Terminal>) {
    let registry = Arc::clone(registry);
    tokio::spawn(async move {
        loop {
            let last = (term.report(), term.records());
            lock(&registry).refresh().ok();
            if !matches!(
                term.wait_until(|t| (t.report(), t.records()) != last, None)
                    .await,
                Ok(Wake::Matched)
            ) {
                lock(&registry).refresh().ok();
                return;
            }
        }
    });
}

pub(crate) async fn kill(registry: &Shared, name: &str) -> Result<TerminalInfo, RpcError> {
    kill_run(registry, name, None).await
}

pub(crate) async fn kill_run(
    registry: &Shared,
    name: &str,
    run: Option<&str>,
) -> Result<TerminalInfo, RpcError> {
    let (was, term) = {
        let mut reg = lock(registry);
        reg.refresh()?.settled(name)?;
        reg.run_of(name, run)?;
        let term = reg.kill(name)?;
        (reg.kept(name)?, term)
    };
    let info = if let Some(term) = term {
        let killing = Arc::clone(&term);
        let status = blocking(move || killing.kill(registry::GRACE)).await?;
        let status = status.map_err(|e| RpcError::new(ErrorCode::Internal, e))?;
        lock(registry).killed(was, &term, status)
    } else {
        lock(registry).saved(was)
    };
    let closed = crate::cloud::end(registry, &info).await;
    Ok(lock(registry).left_behind(info, closed))
}

async fn sample(registry: Shared, every: Duration) {
    loop {
        shed_core::clock::rest(every).await;
        for name in lock(&registry).stale_spares() {
            let registry = Arc::clone(&registry);
            tokio::spawn(async move {
                kill(&registry, &name).await.ok();
                let files = lock(&registry).rm(&name).map(|(_, files)| files);
                if let Ok(files) = files {
                    blocking(files).await.ok();
                }
            });
        }
        if let Ok(Ok(procs)) = blocking(|| proctree::system().list()).await {
            for pid in lock(&registry).sample(&procs, shed_core::clock::now()) {
                let end =
                    move || proctree::kill_tree(&proctree::system(), pid, registry::GRACE, || {});
                tokio::spawn(blocking(end));
            }
        }
    }
}

async fn record_stats(registry: &Mutex<Registry>, config: &Path) -> Duration {
    let (wait, dir) = {
        let reg = lock(registry);
        (reg.stats.until_due(shed_core::clock::unix_now()), reg.dir())
    };
    if wait > 0 {
        return Duration::from_secs(wait);
    }
    let Ok(sample) = blocking(move || stats::system(&dir)).await else {
        return Duration::from_secs(1);
    };
    let save = lock(registry).record(sample, config.to_owned());
    if let Ok(Err(e)) = blocking(save).await {
        writeln!(io::stderr(), "shed serve: usage days not aged: {e}").ok();
    }
    let wait = lock(registry).stats.until_due(shed_core::clock::unix_now());
    Duration::from_secs(wait.max(1))
}

/// The checks `shed doctor` prints, for the `doctor` method: the CLI's own code.
pub type Doctor = fn(&Paths) -> Result<Vec<DoctorCheck>, String>;

/// The code `shed serve` hands the server, so the server builds without the CLI and the agent bridge.
#[derive(Debug, Clone, Copy)]
pub struct Hooks {
    /// The checks `shed doctor` prints.
    pub doctor: Doctor,
    /// Closes a gone terminal's ACP session.
    pub close: fn(&TerminalInfo) -> Result<(), Error>,
    /// The MCP servers in the form an agent's record reads.
    pub config: fn(&Provider, &[Value]) -> String,
}

pub fn serve(
    paths: &Paths,
    sample_every: Duration,
    inherit: bool,
    again: handover::Restart,
    hooks: Hooks,
    status: Option<u16>,
) -> Result<(), Error> {
    let served = (|| {
        let inherited = inherit.then(|| handover::take(io::stdin())).flatten();
        if inherited.is_none() && UnixStream::connect(&paths.socket).is_ok() {
            return Err(Error::AlreadyRunning(paths.socket.clone()));
        }
        let _held = handover::hold(paths, inherited.is_some())?;
        raise_open_files();
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .enable_all()
            .build()?;
        let served = runtime.block_on(listen(paths, sample_every, inherited, again, hooks, status));
        runtime.shutdown_background();
        served
    })();
    served.inspect_err(crate::ops::record_fatal)
}

fn stop_signals() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let skipped = [
        Signal::KILL,
        Signal::STOP,
        Signal::ILL,
        Signal::FPE,
        Signal::SEGV,
    ]
    .into_iter()
    .chain([Signal::BUS, Signal::TRAP, Signal::SYS])
    .map(Signal::as_raw)
    .collect::<Vec<_>>();
    for raw in (1..32).filter(|raw| !skipped.contains(raw)) {
        drop(signal(SignalKind::from_raw(raw))?);
    }
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
    })
}

async fn listen(
    paths: &Paths,
    sample_every: Duration,
    inherited: Option<handover::Inherited>,
    again: handover::Restart,
    hooks: Hooks,
    status: Option<u16>,
) -> Result<(), Error> {
    let stop = stop_signals()?;
    if let Some(port) = status {
        crate::ops::heartbeat(port);
    }
    let (listener, masters, early) = inherited.map_or((None, Vec::new(), Vec::new()), |i| {
        (Some(i.listener), i.masters, i.early)
    });
    let (registry, mut handovers) = load(paths, masters, again, hooks)?;
    let links = start(&registry, paths, sample_every).await?;
    let listener = open(paths, listener, early, &registry, &links)?;
    writeln!(
        io::stdout(),
        "shed ready {LONG_VERSION} {}",
        paths.socket.display()
    )
    .ok();
    serving(&listener, &registry, &links, stop, &mut handovers).await;
    links.close_all();
    drain(&registry).await;
    Ok(())
}

pub(crate) fn load(
    paths: &Paths,
    masters: Vec<OwnedFd>,
    again: handover::Restart,
    hooks: Hooks,
) -> io::Result<(Shared, UnboundedReceiver<()>)> {
    let mut loaded = Registry::load(&paths.state, &paths.socket, masters)?;
    (loaded.config, loaded.providers) = (paths.config.clone(), paths.providers());
    loaded.hooks = Some((hooks, paths.clone()));
    let (asked, handovers) = tokio::sync::mpsc::unbounded_channel();
    loaded.control = Some(Arc::new(handover::Control { again, asked }));
    let registry = Arc::new(Mutex::new(loaded));
    for (_, term) in lock(&registry).running() {
        watch(&registry, term);
    }
    Ok((registry, handovers))
}

pub(crate) async fn start(
    registry: &Shared,
    paths: &Paths,
    sample_every: Duration,
) -> io::Result<Arc<links::Links>> {
    tokio::spawn(registry::keep_saved(Arc::clone(registry)));
    tokio::spawn(sample(Arc::clone(registry), sample_every));
    let first = record_stats(registry, &paths.config).await;
    let (recorder, config) = (Arc::clone(registry), paths.config.clone());
    tokio::spawn(async move {
        let mut wait = first;
        loop {
            shed_core::clock::rest(wait).await;
            wait = record_stats(&recorder, &config).await;
        }
    });
    let control = paths.socket.parent().unwrap_or(Path::new("."));
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(control)?;
    let (links, watched) = links::Links::new(paths.config.clone(), control.to_owned());
    let links = Arc::new(links);
    let changes = Arc::clone(&links.changes);
    crate::accounts::noted(registry, &changes).await;
    tokio::spawn(crate::accounts::beat(Arc::clone(registry), changes));
    tokio::spawn(crate::probe::daily(
        Arc::clone(registry),
        paths.config.clone(),
    ));
    crate::flows::machine::start(&links, registry, &paths.state);
    tokio::spawn(crate::flows::run(Arc::clone(registry), Arc::clone(&links)));
    crate::proxy::start(registry, watched, bind(&crate::proxy::socket(control))?);
    crate::cloud::spawn_sweeper(registry);
    if let Err(e) = crate::inside::listen(registry, &links, &paths.state) {
        writeln!(io::stderr(), "shed serve: no inside socket: {e}").ok();
    }
    Ok(links)
}

pub(crate) fn open(
    paths: &Paths,
    inherited: Option<std::os::unix::net::UnixListener>,
    early: Vec<UnixStream>,
    registry: &Shared,
    links: &Arc<links::Links>,
) -> io::Result<tokio::net::UnixListener> {
    let listener = match inherited {
        Some(listener) => tokio::net::UnixListener::from_std(listener)?,
        None => bind(&paths.socket)?,
    };
    let early = early.into_iter().map(tokio::net::UnixStream::from_std);
    let early = early.collect::<io::Result<Vec<_>>>()?;
    for s in early {
        tokio::spawn(connection(
            Arc::clone(registry),
            Arc::clone(links),
            s,
            false,
        ));
    }
    Ok(listener)
}

async fn serving(
    listener: &tokio::net::UnixListener,
    registry: &Shared,
    links: &Arc<links::Links>,
    stop: impl Future<Output = ()>,
    handovers: &mut UnboundedReceiver<()>,
) {
    let mut stop = std::pin::pin!(stop);
    loop {
        tokio::select! {
            () = accept(listener, registry, links, false) => {}
            () = &mut stop => break,
            Some(()) = handovers.recv() => {
                let (why, back) = handover::run(registry, links, listener).await;
                for (_, term) in back {
                    watch(registry, term);
                }
                writeln!(io::stderr(), "shed serve: no handover: {why}").ok();
            }
        }
    }
}

pub(crate) async fn drain(registry: &Shared) {
    let saved = lock(registry).close();
    saved.await;
    let rest = lock(registry).release_lanes();
    let ends = rest
        .into_iter()
        .map(|t| blocking(move || t.kill(registry::GRACE)));
    futures::future::join_all(ends).await;
}

pub(crate) fn bind(socket: &Path) -> io::Result<tokio::net::UnixListener> {
    match fs::remove_file(socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = tokio::net::UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub(crate) async fn accept(
    listener: &tokio::net::UnixListener,
    registry: &Shared,
    links: &Arc<links::Links>,
    inside: bool,
) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::spawn(connection(
                    Arc::clone(registry),
                    Arc::clone(links),
                    stream,
                    inside,
                ));
            }
            Err(e) => {
                writeln!(io::stderr(), "shed serve: accept: {e}").ok();
                shed_core::clock::rest(Duration::from_secs(1)).await;
            }
        }
    }
}

fn raise_open_files() {
    let old = getrlimit(Resource::Nofile);
    let cap = if cfg!(target_os = "macos") {
        runner::output("/usr/sbin/sysctl", ["-n", "kern.maxfilesperproc"], &[])
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok()?.trim().parse().ok())
    } else {
        None
    };
    let target = match (old.maximum, cap) {
        (Some(hard), Some(cap)) => Some(hard.min(cap)),
        (hard, None) => hard,
        (None, cap) => cap,
    };
    if (old.current).is_none_or(|soft| target.is_some_and(|target| soft >= target)) {
        return;
    }
    let new = Rlimit {
        current: target,
        ..old
    };
    if let Err(e) = setrlimit(Resource::Nofile, new) {
        let show = |n: Option<u64>| n.map_or_else(|| "unlimited".to_owned(), |n| n.to_string());
        let (from, to) = (show(old.current), show(new.current));
        writeln!(
            io::stderr(),
            "shed serve: open-file limit {from} -> {to}: {e}"
        )
        .ok();
    }
}
