#![forbid(unsafe_code)]

pub mod accounts;
pub mod agents;
pub mod call;
pub mod changes;
pub mod cloud;
pub mod config;
pub mod events;
#[cfg(test)]
mod fake;
pub mod fds;
pub mod files;
pub mod install;
pub mod lane;
pub mod limit;
pub mod machines;
pub mod mcp;
pub mod models;
pub mod older;
pub mod ops;
pub mod providers;
pub mod relay;
pub mod sandbox;
pub mod screen;
pub mod secrets;
pub mod slots;
pub mod stale_lock;
pub mod stats;
#[cfg(test)]
mod temp;
pub mod tools;
pub mod uploads;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

#[cfg(test)]
use providers::Catalog;
pub use shed_core::{clock, host, proctree, runner};
pub use shed_proto as proto;
pub use shed_search as search;
#[cfg(test)]
use temp::temp_dir;
use tokio::io::AsyncWriteExt as _;

/// Errors from the server and the client.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HOME is not set")]
    NoHome,
    #[error("XDG_RUNTIME_DIR is not set; pass a directory with --dir")]
    NoRuntimeDir,
    #[error("a shed server already runs on {0}")]
    AlreadyRunning(PathBuf),
    #[error(transparent)]
    Client(#[from] shed_client::Error),
    #[error("acp: {0}")]
    Acp(String),
    #[error("{auth}{0}", auth = lane::AUTH)]
    Auth(String),
    #[error("agents: {0}")]
    Agents(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{0}")]
    Config(String),
    #[error("no machine {0}; see `shed machine ls`")]
    NoMachine(String),
    #[error(
        "SHED_VERSION: shed {here} here, {there} on {machine}; put both on main's latest release: \
         `shed self-update` on each (docs/self-update.md)"
    )]
    MachineVersion {
        machine: String,
        here: String,
        there: String,
    },
    #[error(
        "no answer from shed on {machine}: {said}; check that `ssh {target} shed hello` works with key login \
         and that a server runs there (`shed serve --detach`)"
    )]
    Unreachable {
        machine: String,
        target: String,
        said: String,
    },
}

/// Where a server listens and keeps its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The Unix socket.
    pub socket: PathBuf,
    /// The state file.
    pub state: PathBuf,
    /// The config file (machines).
    pub config: PathBuf,
}

impl Paths {
    /// The user's provider records, `providers/` beside the config file.
    #[must_use]
    pub fn providers(&self) -> PathBuf {
        self.config.with_file_name("providers")
    }

    /// `shed.sock` and `state.json`, both in `dir`.
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            socket: dir.join("shed.sock"),
            state: dir.join("state.json"),
            config: dir.join("config.toml"),
        }
    }

    pub fn user() -> Result<Self, Error> {
        let mut paths = Self::user_default()?;
        if let Some(inside) = config::var_os("SHED_SOCKET").filter(|v| !v.is_empty()) {
            paths.socket = inside.into();
        }
        Ok(paths)
    }

    fn user_default() -> Result<Self, Error> {
        let var = |k| config::var_os(k).filter(|v: &OsString| !v.is_empty());
        let home = var("HOME").map(PathBuf::from).ok_or(Error::NoHome);
        if cfg!(target_os = "macos") {
            let lib = home?.join("Library");
            return Ok(Self {
                socket: lib.join("Caches/shed/shed.sock"),
                state: lib.join("Application Support/shed/state.json"),
                config: lib.join("Application Support/shed/config.toml"),
            });
        }
        let runtime = var("XDG_RUNTIME_DIR").ok_or(Error::NoRuntimeDir)?;
        let home = home?;
        let xdg = |k, default| var(k).map_or_else(|| home.join(default), PathBuf::from);
        Ok(Self {
            socket: PathBuf::from(runtime).join("shed.sock"),
            state: xdg("XDG_STATE_HOME", ".local/state").join("shed/state.json"),
            config: xdg("XDG_CONFIG_HOME", ".config").join("shed/config.toml"),
        })
    }
}

pub const HEARTBEAT: Duration = Duration::from_secs(15);
pub const WRITE_TIMEOUT: Duration = HEARTBEAT.saturating_mul(2);

pub async fn send(out: &mut tokio::net::unix::OwnedWriteHalf, bytes: &[u8]) -> bool {
    matches!(
        clock::timeout(WRITE_TIMEOUT, out.write_all(bytes)).await,
        Ok(Ok(()))
    )
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
