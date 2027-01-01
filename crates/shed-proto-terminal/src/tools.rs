//! A run's MCP servers and CLIs: `shed-tools`' list, host MCP registry, `tools.check` and the proxy's own call.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use shed_tools::{
    AgentConfig, CheckParams, CheckReply, Cli, Kind, Loaded, MCP_SECRET_SCOPE, Missing, Ref, Refs,
    Server, ServerOverride, Source, Tools, Version, Via, Why, looks_like_a_key, masked_arg,
    masked_url, merge, parse, parse_mcp_json,
};

/// `tools.proxy` params: which server of which terminal's list.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct ProxyParams {
    /// The terminal whose `run` listed it.
    pub terminal: String,
    /// The server's name in that list.
    pub server: String,
}

fn default_true() -> bool {
    true
}

/// One host-level MCP server definition (`mcp.set`, persisted in `mcp-servers.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct McpServerEntry {
    /// The server's name, as the agent sees it.
    pub name: String,
    /// How it is reached.
    #[serde(flatten)]
    pub source: Source,
    /// The tools the agent may see and call; absent: all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// The secret store scope for `secret:` refs; absent: `"shed/mcp"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    /// Whether this server is injected into ACP runs by default (`true` when absent).
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl McpServerEntry {
    /// Convert into a resolved [`Server`] stamped with its secret scope (defaulting to [`MCP_SECRET_SCOPE`]).
    #[must_use]
    pub fn into_server(self) -> Server {
        Server {
            name: self.name,
            source: self.source,
            tools: self.tools,
            keys: Some(self.keys.unwrap_or_else(|| MCP_SECRET_SCOPE.to_owned())),
        }
    }
}

/// A host-level MCP server as returned by `mcp.list`, `mcp.set` and `mcp.enable`; never exposes secret values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct McpServerInfo {
    /// The server's name, as the agent sees it.
    pub name: String,
    /// How it is reached; secret and env refs stay by name and plain values are redacted as `***`.
    #[serde(flatten)]
    pub source: Source,
    /// The tools the agent may see and call; absent: all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// The secret store scope for `secret:` refs; absent: `"shed/mcp"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    /// Whether this server is injected into ACP runs by default.
    pub enabled: bool,
    /// For each `secret:NAME` referenced by this server, whether a value is saved in shed's secret store.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secrets: BTreeMap<String, bool>,
}

/// `mcp.enable` params: enable or disable a host-level MCP server.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct McpEnableParams {
    /// The server's name.
    pub name: String,
    /// Whether it is injected into ACP runs by default.
    pub enabled: bool,
}

/// `mcp.remove` params: remove a host-level MCP server.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(deny_unknown_fields)
)]
pub struct McpRemoveParams {
    /// The server's name.
    pub name: String,
}

shed_record::tables!("tools");
