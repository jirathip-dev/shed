//! A run's MCP servers and CLIs: `shed-tools`' list, `tools.check` and the proxy's own call.

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use shed_tools::{
    AgentConfig, CheckParams, CheckReply, Cli, Kind, Loaded, Missing, Ref, Refs, Server, Source,
    Tools, Version, Via, Why,
};

/// `tools.proxy` params: which server of which terminal's list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProxyParams {
    /// The terminal whose `run` listed it.
    pub terminal: String,
    /// The server's name in that list.
    pub server: String,
}
