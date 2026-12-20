use super::env::Env;
use crate::drivers::launch;
use crate::lane::order::{Driver, Order};
use crate::registry::{Registry, load};
use shed_core::{History, Size, Terminal};
use shed_proto::{ErrorCode, RpcError, RunParams};
use std::fs;
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub(in crate::registry) fn size(rows: Option<u16>, cols: Option<u16>) -> Size {
    let (r, c) = crate::config::default_size();
    Size {
        rows: rows.unwrap_or(r),
        cols: cols.unwrap_or(c),
    }
}

pub(in crate::registry) fn spawn(
    size: Size,
    cmd: &[String],
    cwd: &Path,
    idle_after: Option<u64>,
    history: &History,
    env: &[(String, String)],
    order: Option<&Order>,
) -> Result<Terminal, shed_core::Error> {
    let env = env.iter().map(|(k, v)| (k, v));
    let pair = order.map(|_| UnixStream::pair());
    let (ours, theirs) = pair.transpose()?.unzip();
    let term = Terminal::spawn_with(cmd, cwd, env, size, history, theirs.map(Into::into))?;
    if let (Some(ours), Some(order)) = (ours, order) {
        order.hand(&ours, term.master()?.as_fd())?;
    }
    term.set_idle_after(idle_after.map(Duration::from_secs));
    Ok(term)
}

fn command(cmd: &[String], unset: &[String], mem_max_mb: Option<u64>) -> Vec<String> {
    let gone = unset.iter().flat_map(|v| ["-u".to_owned(), v.clone()]);
    let env = (!unset.is_empty()).then(|| "env".to_owned());
    let cmd: Vec<_> = env
        .into_iter()
        .chain(gone)
        .chain(cmd.iter().cloned())
        .collect();
    let scoped = mem_max_mb.filter(|_| crate::limit::scoped());
    scoped.map_or_else(|| cmd.clone(), |mb| crate::limit::in_scope(&cmd, mb))
}

pub(super) fn history(state: &Path, name: &str, redacted: bool) -> History {
    let mut history = load::history(state, name);
    if let Some(log) = &history.log {
        fs::remove_file(log).ok();
    }
    if redacted {
        history.log = None;
    }
    history
}

pub(super) fn start(
    p: &RunParams,
    name: &str,
    history: &History,
    env: &Env,
    order: Option<&Order>,
    mem_max_mb: Option<u64>,
) -> Result<Terminal, RpcError> {
    let cmd = command(&p.cmd, &env.unset, mem_max_mb);
    spawn(
        size(p.rows, p.cols),
        &cmd,
        &p.cwd,
        p.idle_after,
        history,
        &env.vars,
        order,
    )
    .map_err(|e| RpcError::new(ErrorCode::SpawnFailed, format!("{name}: {e}")))
}

impl Registry {
    pub(super) fn order(
        &self,
        p: &RunParams,
        driver: Driver,
        (auto, wrap): (bool, Vec<String>),
        source: &str,
    ) -> Order {
        Order {
            run: launch::sent(p),
            history: None,
            socket: self.socket.clone(),
            state: self.path.clone(),
            providers: self.providers.clone(),
            driver,
            auto,
            wrap,
            source: Some(source.to_owned()),
        }
    }
}
