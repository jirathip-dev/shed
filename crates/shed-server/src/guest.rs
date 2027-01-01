use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::Duration;

use shed_core::host::{self, Host};
use tokio::sync::oneshot;

use crate::serve::{Hooks, accept, drain, load, open, start};
use crate::{Error, Paths, Shared, handover, lock};

const REAPED: Duration = Duration::from_secs(5);

enum Stop {
    Gently,
    Now,
}

/// A `shed serve` on threads of this process, with a [`Host`] of its own; dropping it ends it as a kill does.
pub struct Guest {
    stop: Option<oneshot::Sender<Stop>>,
    thread: Option<JoinHandle<Result<(), Error>>>,
}

impl Guest {
    /// Starts it, and returns once it listens.
    pub fn start(
        host: Arc<Host>,
        paths: Paths,
        sample_every: Duration,
        again: handover::Restart,
        hooks: Hooks,
    ) -> Result<Self, Error> {
        let (stop, stopped) = oneshot::channel();
        let (ready, listens) = std::sync::mpsc::channel();
        let serve = move || {
            let held = handover::hold(&paths, false)?;
            let mut runtime = tokio::runtime::Builder::new_multi_thread();
            let runtime = host::share(&mut runtime)
                .worker_threads(2)
                .enable_all()
                .build()?;
            let served = serve(&paths, sample_every, again, hooks, (ready, stopped));
            let served = runtime.block_on(served);
            runtime.shutdown_timeout(REAPED);
            held.unlock()?;
            served
        };
        let thread = std::thread::spawn(move || host::within(Some(host), serve));
        if listens.recv().is_err() {
            let ended = thread.join().unwrap_or(Ok(()));
            return Err(ended
                .err()
                .unwrap_or(Error::Config("the server panicked".to_owned())));
        }
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    /// Ends it as SIGTERM does: its state is saved, its agents run on.
    pub fn stop(mut self) -> Result<(), Error> {
        self.end(Stop::Gently)
    }

    fn end(&mut self, how: Stop) -> Result<(), Error> {
        if let Some(stop) = self.stop.take() {
            stop.send(how).ok();
        }
        let ended = self.thread.take().map(JoinHandle::join);
        ended.and_then(Result::ok).unwrap_or(Ok(()))
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.end(Stop::Now).ok();
    }
}

async fn serve(
    paths: &Paths,
    sample_every: Duration,
    again: handover::Restart,
    hooks: Hooks,
    (ready, stopped): (Sender<()>, oneshot::Receiver<Stop>),
) -> Result<(), Error> {
    let (registry, _handovers) = load(paths, Vec::new(), again, hooks)?;
    let links = start(&registry, paths, sample_every).await?;
    let listener = open(paths, None, Vec::new(), &registry, &links)?;
    ready.send(()).ok();
    let how = tokio::select! {
        () = accept(&listener, &registry, &links, false) => Stop::Now,
        how = stopped => how.unwrap_or(Stop::Now),
    };
    links.close_all();
    match how {
        Stop::Gently => drain(&registry).await?,
        Stop::Now => {
            drop(listener);
            kill(&registry).await;
        }
    }
    Ok(())
}

async fn kill(registry: &Shared) {
    let running = {
        let registry = lock(registry);
        registry.stop_saving();
        registry.running()
    };
    for (_, term) in &running {
        shed_core::proctree::kill_group(term.pid());
    }
    let until = Some(shed_core::clock::now() + REAPED);
    let reaped = running
        .iter()
        .map(|(_, term)| term.wait_until(|_| false, until));
    futures::future::join_all(reaped).await;
}
