use std::path::PathBuf;

use crate::Hello;

/// One machine's held link, as `machine.ls` shows it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LinkInfo {
    /// Its place in the link flow: down, reconnecting, up, slow or hung, since when and by which row.
    pub flow: crate::flow::Flow<crate::flow::Link>,
    /// When it last left `up` or `slow` (or was first tried), unix seconds; none while up.
    pub last_up: Option<u64>,
    /// Why it is not up: the cut's cause, the event stream's end or the last dial's error; cleared once up.
    pub error: Option<String>,
    /// The relay port of the forward to this host's token proxy, while it is up.
    pub proxy: Option<u16>,
    /// The machine's home folder, once up.
    pub home: Option<PathBuf>,
    /// The machine's `uname -m` once up: `arm64`, `x86_64`.
    pub arch: Option<String>,
    /// The machine's `uname -s` once up, lowercase: `darwin`, `linux`.
    pub os: Option<String>,
    /// The shed there once up, as its `hello` answered: version, build and protocol.
    pub hello: Option<Hello>,
}

/// One row of `machine.ls`: a machine in the list, or one removed in the last 24 h.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineInfo {
    /// The name `--on` takes.
    pub name: String,
    /// Its `ssh` target, `[user@]host`.
    pub target: String,
    /// The `ssh` config file it is reached with, when it has its own.
    pub ssh_config: Option<std::path::PathBuf>,
    /// Its place in the machine flow: added, up, offline, draining, `key_changed` or removed.
    pub flow: crate::flow::Flow<crate::flow::Machine>,
    /// Who last added or removed it: a caller's name, or `file` for a hand edit.
    pub by: Option<String>,
    /// Its held link; none once removed or `key_changed`.
    pub link: Option<LinkInfo>,
}

shed_record::tables!("machines");
