use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Hello;

/// `machine.add` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct MachineParams {
    /// The machine's name.
    pub name: String,
    /// Its `ssh` target, `[user@]host`.
    pub target: String,
}

/// A held link's state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// Connected.
    Up,
    /// Dropped or silent; dialed again.
    Reconnecting,
    /// Never connected, refused (another version), or three dials failed; dialed every 60 s.
    #[default]
    Down,
}

/// One machine's held link, as `machine.links` reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Link {
    /// Up, reconnecting or down.
    pub state: LinkState,
    /// Its place in the link flow: down, reconnecting, up, slow or hung, since when and by which row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<crate::flow::Flow<crate::flow::Link>>,
    /// Since when, unix seconds.
    pub since: u64,
    /// Why it is not up: the cut's cause, the event stream's end or the last dial's error; cleared once up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// When it last left `up` (or was first tried), unix seconds; a retry does not move it, `up` clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down_since: Option<u64>,
    /// The shed there, as its `hello` answered: version, build and protocol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hello: Option<Hello>,
    /// Its `uname -s`, lowercase: `darwin`, `linux`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// Its `uname -m`: `arm64`, `x86_64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    /// Its `HOME`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<PathBuf>,
    /// Its relay port, while the forward to this host's token proxy is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<u16>,
}
