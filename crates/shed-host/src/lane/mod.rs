mod choose;
pub mod launch;
pub mod order;
pub mod portable;
pub mod sessions;
pub mod setting;
pub mod transcript;

use std::path::{Path, PathBuf};

pub use shed_proto::Policy;

/// The states only an ACP lane reports, beside `working`, `done` and `error`.
pub const LANE_STATES: [&str; 4] = ["running", "waiting-approval", "rate-limited", "hibernated"];

pub const AUTH: &str = "auth: ";
pub const GO_ON: &str = "Your account hit its usage limit, so shed moved this session to another account. \
                     Go on where you left off.";

/// Where the bridge of terminal `name` lends its PTY's master to a server on `socket` that starts again.
#[must_use]
pub fn pty_socket(socket: &Path, name: &str) -> PathBuf {
    socket.with_file_name(format!("pty-{name}.sock"))
}
