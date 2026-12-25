use std::io::ErrorKind::BrokenPipe;
use std::os::unix::process::ExitStatusExt as _;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustix::process::{Pid, WaitId, WaitIdOptions, WaitOptions, waitid, waitpid};
use tokio::runtime::{Builder, Handle, Runtime, RuntimeFlavor::MultiThread};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;

use super::Terminal;
use super::status::{Status, bump};
use crate::Error;
use crate::proctree::{self, ProcessTable as _, Usage};
use crate::runner::ExitStatus;

const REAP: Duration = Duration::from_millis(20);

impl Terminal {
    pub fn try_wait(&self) -> Result<Option<ExitStatus>, Error> {
        let exit = self.watch.borrow().exit;
        Ok(exit.transpose().map_err(std::io::Error::from)?)
    }

    pub fn usage(&self) -> Result<Usage, Error> {
        let procs = proctree::system().under(self.pid)?;
        Ok(proctree::usage(&proctree::tree(
            &procs,
            self.pid,
            &std::collections::BTreeSet::new(),
        )))
    }

    pub fn kill(&self, grace: Duration) -> Result<ExitStatus, Error> {
        proctree::kill_tree(&proctree::system(), self.pid, grace, || {});
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            crate::clock::sleep(REAP);
        }
    }
}

pub(super) fn runtime() -> Result<Handle, Error> {
    static RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();
    let one = || {
        Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
    };
    let own = || {
        RUNTIME
            .get_or_init(|| one().ok())
            .as_ref()
            .map(Runtime::handle)
    };
    let pooled = Handle::try_current()
        .ok()
        .filter(|h| h.runtime_flavor() == MultiThread);
    let runtime = pooled.or_else(|| own().cloned());
    runtime.ok_or_else(|| Error::Io(std::io::Error::other("no runtime")))
}

pub(super) fn is_child(pid: Pid) -> bool {
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    waitid(WaitId::Pid(pid), options).is_ok()
}

fn wait_pid(pid: Pid, options: WaitOptions) -> std::io::Result<Option<ExitStatus>> {
    let status = waitpid(Some(pid), options)?;
    Ok(status.map(|(_, s)| ExitStatus::from_raw(s.as_raw())))
}

async fn thread(mut exit: watch::Receiver<Option<ExitStatus>>) -> Option<ExitStatus> {
    *exit.wait_for(Option::is_some).await.ok()?
}

pub(super) async fn reap(pid: Pid, watch: Arc<watch::Sender<Status>>) {
    let exit = match crate::runner::stand::exit(pid.as_raw_nonzero().get()) {
        Some(exit) => Ok(thread(exit).await),
        None => process(pid).await,
    };
    let exit = exit.and_then(|s| s.ok_or(BrokenPipe.into()));
    bump(&watch, |s| {
        s.exit = Some(exit.map_err(|e| e.kind()));
        s.end(true);
    });
}

async fn process(pid: Pid) -> std::io::Result<Option<ExitStatus>> {
    let mut exits = signal(SignalKind::child()).ok();
    let mut exit = wait_pid(pid, WaitOptions::NOHANG);
    while let (Ok(None), Some(signals)) = (&exit, &mut exits) {
        exits = signals.recv().await.and(exits.take());
        exit = wait_pid(pid, WaitOptions::NOHANG);
    }
    match exit {
        Ok(None) => tokio::task::spawn_blocking(move || wait_pid(pid, WaitOptions::empty()))
            .await
            .unwrap_or_else(|e| Err(e.into())),
        done => done,
    }
}
