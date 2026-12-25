use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use shed_record::Record;

use shed_proto_acp::AcpSession;

use crate::Parent;
use shed_proto_flow::flow::{Flow, Life};

/// `state` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct StateParams {
    /// The terminal's name.
    pub name: String,
    /// The reported state and note.
    #[serde(flatten)]
    pub report: Reported,
}

/// A state a terminal's program reported.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Reported {
    /// `working`, `blocked`, `done` or `error`; `idle` from OSC 7501 or the `idle_after` fallback.
    pub state: String,
    /// A free-text note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The other agent's escape the state came from, e.g. `jan-osc9999`; absent for shed's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_source: Option<String>,
    /// Where the state came from: `reported` or `silence` (`idle_after`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// OSC 7501's record path, e.g. `build/tests`; absent for the terminal's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Why it is blocked: `permission`, `question` or `auth`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Percent done, 0–100, while working or blocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// The program's stable name, e.g. `make`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// A short label (OSC 7501's `title`, decoded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A one-line description (OSC 7501's `msg`, decoded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg: Option<String>,
    /// ACP, `running` after the turn ended: every live process the agent left running, with those below it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ChildProc>,
}

/// A process an ACP agent started that outlived its turn, as `reported.children` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ChildProc {
    /// Its id.
    pub pid: i32,
    /// Its parent's id: another child's, or the agent's own process for a top-level one.
    pub ppid: i32,
    /// Seconds since it started, as of this report.
    pub elapsed_s: u64,
    /// Its whole command line, arguments joined by spaces.
    pub command: String,
}

/// A terminal's process tree's resource use at the last sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Resources {
    /// Summed resident memory, in MiB.
    pub rss_mb: u64,
    /// CPU use since the previous sample, in percent of one core.
    pub cpu_pct: u64,
    /// ACP: the agent's own processes' memory, in MiB: the bridge, and the adapter and agent as the turn began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_mb: Option<u64>,
    /// ACP: the memory of everything else in the tree, what the agent started, in MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_mb: Option<u64>,
}

/// A terminal, as `run`, `ls`, `get`, `kill` and `rm` return it: `id` is its run's id; `flow` is its place in the
/// terminal flow (`starting`, `running`, `asleep`, `done`, `exited` while shed ends what the program left, `gone` once
/// nothing of it runs) with `since`, `row` and `stuck` while a row gave up; `exit` is the
/// exit status (128 + N for signal N), `null` while running or when the program was lost in a server restart;
/// `pid` is set while running; `reported` is the state the program last reported (absent until then), with OSC
/// 7501's `kind`, `progress`, `app`, `title` and `msg` when it sent them, an ACP lane's `children` (every process its
/// agent left running after the turn, with its whole command), or `stuck` while the program has left
/// input unread for over a second (`send`, `keys` and `acp.model` then fail, their input queued); `records` are
/// its OSC 7501 reports with an `id`, one per id; `idle_after` is set when the `idle` fallback is on;
/// `resources` is the process tree's memory (MiB) and CPU (percent of one core) at the last sample, while
/// running; an ACP terminal's `session` is its agent session (`id`, for `run`'s `resume`; the current `model`
/// and the `models`, `[id, name]`; `run`'s `mcp_servers` with each env and header value as `***`; the agent's
/// slash `commands`, `[name, description, hint]`; its last `usage`: `used` and `size` of the context window in
/// tokens, and the `cost` when sent); `parent` names the terminal that started it (absent without one), with
/// `outlive` and `notify` as `run` set them; `redacted` (a login's terminal) means `read`, `screen.watch`,
/// `wait`'s `output` and its events show its text with anything like a token as `[redacted]`, and `attach` is refused;
/// `account` is the account it runs on.
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an independent fact of the wire shape"
)]
pub struct TerminalInfo {
    /// The unique name.
    pub name: String,
    /// The run's id: `run`'s `id`, else one shed made; the same id again answers this run.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Labels, `k=v`.
    pub labels: BTreeMap<String, String>,
    /// The working directory.
    pub cwd: PathBuf,
    /// The program and its arguments.
    pub cmd: Vec<String>,
    /// Comes back as a shell after a server restart.
    pub keep: bool,
    /// Its place in the terminal flow: `starting`, `running`, `asleep`, `done`, `exited` or `gone`, since when, by which row.
    #[serde(default = "crate::life::free")]
    pub flow: Flow<Life>,
    /// The exit status once exited (128 + N for signal N); `null` while running or when lost.
    pub exit: Option<i32>,
    /// The program's pid while running.
    pub pid: Option<i32>,
    /// The state the program last reported, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported: Option<Reported>,
    /// The OSC 7501 records the program reported with an `id`, least recently updated first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Reported>,
    /// The `idle` fallback's silence, in seconds, if on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_after: Option<u64>,
    /// The process tree's resource use at the last sample, while running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
    /// The ACP agent the program bridges, for an ACP terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp: Option<String>,
    /// The ACP agent session, from the bridge's last `session` event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<AcpSession>,
    /// The terminal that started it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Parent>,
    /// The most memory its process tree may hold, in MB, if limited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_max_mb: Option<u64>,
    /// Its screen passes through `redact` on every read, and `attach` is refused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub redacted: bool,
    /// The account it runs on (`run`'s `account`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Its account is `auto`'s pick: a limit or `account.use` moves it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// It runs inside `srt` (`run`'s `sandbox`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandboxed: bool,
    /// The client that ran it, as the server stamped it from that connection's `hello`; no client sets or changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Cloud VM metadata when running on a throwaway cloud VM (`run`'s `cloud`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<crate::CloudInfo>,
}

/// The label key no client may set: a terminal's `source` is the server's stamp.
pub const SOURCE: &str = "source";

/// `label.set` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct LabelSetParams {
    /// The terminal's name, `<machine>/<name>` for one on a linked machine.
    pub name: String,
    /// The changes, in order: `k=v` sets `k` to `v`, a bare `k` removes it.
    pub labels: Vec<String>,
}
