use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How an ACP bridge answers the agent's permission requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    /// Pick the first `allow_once` (else `allow_always`) option.
    Allow,
    /// Pick the first `reject_once` (else `reject_always`) option.
    Deny,
    /// Report `blocked` and wait for `shed approve`.
    #[default]
    Ask,
    /// Run `judge` for each request and pick by its `allow` or `deny`; it fails closed.
    Judge,
}

/// `run` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an independent switch of the run"
)]
pub struct RunParams {
    /// The terminal's name, unique per server; `[A-Za-z0-9._-]+`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The run's id, `[A-Za-z0-9._-]{1,64}`: the same id again answers the same run, so a retry never starts a second; default one shed makes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Take the name from a holder that is `exited` or `gone`, in the same call; a live holder is still `NAME_TAKEN`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replace: bool,
    /// Labels, `k=v`.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// The working directory (absolute).
    pub cwd: PathBuf,
    /// Come back as a shell after a server restart.
    #[serde(default)]
    pub keep: bool,
    /// Report `idle` after this many seconds without output, until the program reports a state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_after: Option<u64>,
    /// The program and its arguments; with `acp`, the agent's ACP adapter (empty: the installed
    /// agent's), which the server wraps in its own bridge.
    pub cmd: Vec<String>,
    /// ACP: the model, in the words of the agent's record for the driver the server picks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// ACP: the effort, one of the record's `efforts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Variables for the program, over the server's own. Kept in memory only; never saved or shown.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The ACP agent the program bridges (`shed run --acp`): `read` renders its transcript.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp: Option<String>,
    /// ACP: how the bridge answers permission requests (default `ask`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
    /// ACP, `policy` `judge`: the judge's program and arguments, a request as JSON on its stdin.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub judge: Vec<String>,
    /// ACP, `policy` `judge`: seconds the judge may take before the request is denied (default 30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judge_secs: Option<u64>,
    /// ACP: continue this session: shed's transcript of it is replayed, then
    /// the agent loads it (`session/load`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// Fork this ACP session at its current tip on a fresh local launch. Requires
    /// `session/fork` support and excludes `resume`, `replace`, `warm` and `machine`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork: Option<String>,
    /// Start fresh with recent completed text turns from this local Shed session in the
    /// same workspace. Sends that context to the selected agent on the first prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portable_from: Option<String>,
    /// ACP: MCP servers for the agent, in ACP's shapes: stdio `{name, command, args, env}`, or
    /// `{type: "http" | "sse", name, url, headers}`. Kept in memory only; send them again to resume.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<Value>,
    /// ACP: the MCP servers and CLIs the agent needs (`tools.check`'s list), layered over host and project defaults
    /// unless `no_default_mcp` is set; refuses `TOOLS_MISSING` when one cannot load; not with `mcp_servers`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<crate::Tools>,
    /// ACP: skip host-level default MCP servers and project-layer `.agents/tools.toml` / `.mcp.json`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_default_mcp: bool,
    /// ACP: trust the project layer in `cwd`, letting its servers read shed's secrets or environment.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trust_project: bool,
    /// ACP: the session's options, sent unchanged as `_meta` on `session/new` and `session/load`;
    /// which keys exist is the agent's business. Callers set it per run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, Value>>,
    /// ACP: never hibernate the agent when idle.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_hibernate: bool,
    /// ACP: take this recipe's ready spare session if there is one, and keep a spare ready for the next run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warm: bool,
    /// The most memory the terminal's process tree may hold, in MB; default the server's `$SHED_MEM_MAX`, else none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_max_mb: Option<u64>,
    /// Start it on this machine, over its held link (`machine.ls`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// The terminal that started it (`shed run` sends `$SHED`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Parent>,
    /// Rows; default the server's `$SHED_SIZE`, else 50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u16>,
    /// Columns; default the server's `$SHED_SIZE`, else 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cols: Option<u16>,
    /// ACP, on the main host: run on this account of the agent's provider (`account.ls`); none sets nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Run it inside `srt` with these rules (ACP: the agent, not its bridge); no `srt` there is `SANDBOX_MISSING`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<crate::Sandbox>,
}

/// A child's link to the terminal that started it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Parent {
    /// The parent terminal's name.
    pub name: String,
    /// Keep running when the parent's program ends; otherwise the child is killed with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outlive: bool,
    /// Type a `[shed]` note into the parent when the child blocks, errors or ends, while the parent is not
    /// working.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notify: bool,
}
