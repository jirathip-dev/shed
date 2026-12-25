use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

use crate::Hello;

/// One machine's held link, as `machine.ls` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct LinkInfo {
    /// Its place in the link flow: down, reconnecting, up, slow or hung, since when and by which row.
    pub flow: crate::flow::Flow<crate::flow::Link>,
    /// When it last left `up` or `slow` (or was first tried), unix seconds; none while up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_up: Option<u64>,
    /// Why it is not up: the cut's cause, the event stream's end or the last dial's error; cleared once up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The relay port of the forward to this host's token proxy, while it is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<u16>,
    /// The machine's home folder, once up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<PathBuf>,
    /// The machine's `uname -m` once up: `arm64`, `x86_64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    /// The machine's `uname -s` once up, lowercase: `darwin`, `linux`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// The shed there once up, as its `hello` answered: version, build and protocol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hello: Option<Hello>,
}

/// One row of `machine.ls`: a machine in the list, or one removed in the last 24 h.
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct MachineInfo {
    /// The name `--on` takes.
    pub name: String,
    /// Its `ssh` target, `[user@]host`.
    pub target: String,
    /// The `ssh` config file it is reached with, when it has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_config: Option<std::path::PathBuf>,
    /// Its place in the machine flow: added, up, offline, draining, `key_changed` or removed.
    pub flow: crate::flow::Flow<crate::flow::Machine>,
    /// Who last added or removed it: a caller's name, or `file` for a hand edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Its held link; none once removed or `key_changed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkInfo>,
}
