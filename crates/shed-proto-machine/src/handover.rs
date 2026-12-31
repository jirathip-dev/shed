//! The `handover` methods.

use std::path::PathBuf;

use shed_record::record;

/// `handover.check` params.
#[record(Default, Eq)]
pub struct HandoverCheckParams {
    /// The build the binary must be.
    pub build: String,
    /// The binary's path.
    pub candidate: PathBuf,
}

/// `handover` params.
#[record(Default, Eq)]
pub struct HandoverParams {
    /// The build the server's own binary must be now.
    pub build: String,
}

/// The answer to `handover.check` and `handover`.
#[record(Eq)]
pub struct Handover {
    /// The server's build.
    pub from: String,
    /// The binary's build.
    pub to: String,
    /// The running terminals that cross.
    pub terminals: usize,
}
