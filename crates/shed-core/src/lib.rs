#![forbid(unsafe_code)]

pub mod b64;
pub mod clock;
pub mod history;
pub mod host;
pub mod keys;
pub mod proctree;
pub mod redact;
pub mod rfc3339;
pub mod runner;
pub mod screen;
pub mod terminal;

use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(test)]
mod log_tests;
#[cfg(test)]
mod temp;

pub use history::History;
pub use proctree::Usage;
pub use redact::redact;
pub use screen::{Child, Color, Pen, Report, Run, STATES, Screen, Size, Snapshot};
pub use terminal::{Detached, Terminal, Wake};

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Errors from shed-core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("empty command")]
    EmptyCommand,
    #[error("unknown key: {0:?}")]
    UnknownKey(String),
    #[error("pty: {0}")]
    Pty(#[from] pty_process::Error),
    #[error("stuck: the program has not taken its input; it stays queued")]
    Stuck,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
