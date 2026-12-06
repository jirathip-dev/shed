//! The agents shed has: installed adapters and the `agents` calls.

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Provider;

/// One installed ACP agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Agent {
    /// The registry id.
    pub id: String,
    /// The pinned version.
    pub version: String,
    /// The distribution it came from: `binary`, `npx` (installed once with npm, run by `node`) or `uvx`.
    pub distribution: String,
    /// The ACP adapter's command line (`env K=V …` first when the registry sets variables).
    pub cmd: Vec<String>,
    /// The registry's display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The registry's icon, as it gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// One `agents` entry: an agent shed has a provider record for, installed, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AgentInfo {
    /// The ACP agent id.
    pub id: String,
    /// The name to show: the record's, else the registry's; none means show the id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The icon to show, as its source gives it: the record's, else the registry's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Where the record came from: `built-in` or the user file's path.
    pub source: Option<String>,
    /// The provider record.
    pub provider: Option<Provider>,
    /// The installed adapter.
    pub installed: Option<Agent>,
    /// The medians of its last sessions' timings, when any session got a first token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medians: Option<Medians>,
}

/// An agent's medians over its last `$SHED_MEDIAN_OF` (default 20) ACP sessions that got a first token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Medians {
    /// How many sessions they are over.
    pub sessions: u64,
    /// The median of [`crate::AcpSession::ready_ms`].
    pub ready_ms: u64,
    /// The median of [`crate::AcpSession::first_token_ms`].
    pub first_token_ms: u64,
}

/// `agents` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AgentsParams {
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `agents.match` params: an agent's id and text to apply its rules to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct MatchParams {
    /// The ACP agent id.
    pub id: String,
    /// The text, e.g. a pane's screen.
    pub text: String,
    /// Run it on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `agents.match` result: the lines the agent's rules find.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Matched {
    /// The first line that says a usage limit was hit (the state `rate-limited`).
    pub limit: Option<String>,
    /// The reset time that line gives.
    pub resets: Option<String>,
    /// The first line that says the login expired.
    pub auth: Option<String>,
}

/// `agents.install` params: the agent to install, or to update to the registry's version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AgentsInstall {
    /// The ACP agent id.
    pub id: String,
    /// The registry to read, a URL or a file (default the ACP registry).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,
}
