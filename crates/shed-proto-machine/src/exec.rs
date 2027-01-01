use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::Span;

/// The most bytes one `exec` or `file.read` reply carries: 8 MiB.
pub const REPLY_LIMIT: u64 = 8 << 20;

/// `exec` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExecParams {
    /// The program and its arguments.
    pub cmd: Vec<String>,
    /// Its working directory; default the server's.
    pub cwd: Option<PathBuf>,
    /// End it after this many seconds.
    pub timeout: Option<f64>,
    /// Bytes fed to its stdin, then closed.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub stdin: Vec<u8>,
    /// Variables for it, over the server's own. Kept in memory only.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub env: BTreeMap<String, String>,
    /// Run it on this machine, over its held link.
    pub machine: Option<String>,
    /// Run it inside `srt` with these rules; no `srt` there is `SANDBOX_MISSING`.
    pub sandbox: Option<shed_proto_acp::Sandbox>,
    /// Run it only once this slot is taken, held until it ends; not taken within `wait_s` is `IO` and nothing ran.
    pub slot: Option<crate::Slot>,
}

/// `exec` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExecResult {
    /// The exit code, or 128 + the signal that ended it.
    pub code: i32,
    /// What it wrote to stdout.
    pub stdout: Vec<u8>,
    /// What it wrote to stderr.
    pub stderr: Vec<u8>,
}

/// `file.read` and `file.write` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FileParams {
    /// The file.
    pub path: PathBuf,
    /// `file.write`: its new bytes.
    pub data: Option<Vec<u8>>,
    /// `file.read`: only these lines.
    pub lines: Option<Span>,
    /// `file.write`: the file's mode (e.g. `0o600`), set before any byte is written; default the old file's.
    pub mode: Option<u32>,
    /// The machine it is on, over its held link.
    pub machine: Option<String>,
}

shed_record::tables!("exec");
