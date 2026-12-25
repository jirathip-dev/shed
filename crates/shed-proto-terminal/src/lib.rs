//! The terminal methods' params and results, and a terminal as it is listed.
#![forbid(unsafe_code)]

mod cloud;
mod history;
mod info;
mod io;
mod life;
mod run;
pub mod tools;
mod wait;

pub use cloud::*;
pub use history::*;
pub use info::*;
pub use io::*;
pub use run::*;
pub use tools::{
    AgentConfig, CheckParams, CheckReply, Cli, Loaded, MCP_SECRET_SCOPE, McpEnableParams,
    McpRemoveParams, McpServerEntry, McpServerInfo, Missing, ProxyParams, Ref, Refs, Server,
    ServerOverride, Tools, Version, Via, Why, looks_like_a_key, merge, parse, parse_mcp_json,
};
pub use wait::*;
