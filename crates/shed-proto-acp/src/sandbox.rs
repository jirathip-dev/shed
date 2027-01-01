//! A command run inside `srt`: what it may read, write and reach, besides what shed always allows and denies.

use std::path::PathBuf;

/// `run`'s and `exec`'s `sandbox`: the caller's folders and hosts; shed adds the system's, the agent's and its own denies.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct Sandbox {
    /// Folders and files it may read, besides the system's own.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub read: Vec<PathBuf>,
    /// Folders and files it may write (and read).
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub write: Vec<PathBuf>,
    /// Reads denied even inside an allowed folder.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub deny: Vec<PathBuf>,
    /// Domains it may reach (`*.example.com` allowed); none: no network.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub hosts: Vec<String>,
    /// Unix sockets it may connect to, besides the inside socket.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub sockets: Vec<PathBuf>,
    /// macOS mach services it may look up, besides srt's defaults.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub mach: Vec<String>,
    /// Its own temp folder; default one shed makes for it in its state folder.
    pub tmp: Option<PathBuf>,
}

/// An agent record's `[sandbox]`: what the agent itself needs inside, `~` for home and `{config}` for the run's
/// config folder (its account's, else the record's `default_folder`).
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(default, deny_unknown_fields)
)]
pub struct SandboxNeeds {
    /// The variable `srt` takes the run's temp folder from.
    #[cfg_attr(false, null)]
    pub tmp_var: Option<String>,
    /// Folders and files it reads.
    pub read: Vec<String>,
    /// Folders and files it writes.
    pub write: Vec<String>,
    /// Domains it reaches.
    pub hosts: Vec<String>,
}

shed_record::tables!("sandbox");
