use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A session shed ran, `sessions/<id>.json` beside the state file: `agents sessions` lists these, `run
/// --resume <id>` continues one. Its transcript is `sessions/<id>.jsonl`; in a file name each byte of `id`
/// outside `[A-Za-z0-9._-]` is `%XX`. Kept `keep_days` of `[sessions]` in the config file days (else
/// `$SHED_SESSIONS_KEEP`, else 30) after its last turn; `rm` of its terminal deletes both at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct SessionRecord {
    /// The agent's session id.
    pub id: String,
    /// The agent id of `run --acp`.
    pub agent: String,
    /// The folder it ran in.
    pub cwd: PathBuf,
    /// The first prompt's first line, at most 80 characters.
    pub title: String,
    /// When its last turn ended, else when it started, unix seconds.
    pub updated: u64,
    /// How many turns it has had.
    pub turns: u64,
    /// Its terminal's labels: those of `run`, then each `label.set`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    /// Its terminal's `source`, the server's stamp at `run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The transcript's path; filled in by `agents sessions`, not stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<PathBuf>,
    /// The resolved layered MCP servers and CLIs of this session (refs only, never secret values), reused on `--resume`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<crate::Tools>,
    /// Whether this session opted out of default MCP servers (`--no-default-mcp`), preserved on `--resume`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_default_mcp: bool,
}

/// `sessions.ls` params: every filter given must match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct SessionsLsParams {
    /// Only sessions of this agent id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Only sessions carrying every one of these labels.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    /// Only sessions of this `source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl SessionsLsParams {
    /// Whether `record` passes every filter.
    #[must_use]
    pub fn keeps(&self, record: &SessionRecord) -> bool {
        self.agent.as_ref().is_none_or(|a| *a == record.agent)
            && (self.source.as_ref()).is_none_or(|s| record.source.as_ref() == Some(s))
            && (self.labels.iter()).all(|(k, v)| record.labels.get(k) == Some(v))
    }
}
