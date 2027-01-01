//! The `handover` methods.

use std::path::PathBuf;

/// `handover.check` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HandoverCheckParams {
    /// The build the binary must be.
    pub build: String,
    /// The binary's path.
    pub candidate: PathBuf,
}

/// `handover` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HandoverParams {
    /// The build the server's own binary must be now.
    pub build: String,
}

/// The answer to `handover.check` and `handover`.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Handover {
    /// The server's build.
    pub from: String,
    /// The binary's build.
    pub to: String,
    /// The running terminals that cross.
    pub terminals: usize,
}

shed_record::tables!("handover");
