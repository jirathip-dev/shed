use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A per-run key of the token proxy; never the key itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ProxyKey {
    /// The first 8 hex digits of its sha256.
    pub id: String,
    /// `<machine>/<name>`: the run it was made for.
    pub terminal: String,
    /// The record's `agent` name.
    pub provider: String,
    /// The account whose token signs its calls now.
    pub account: String,
    /// When it was made.
    pub created: u64,
    /// The id of the run it was made for, on its machine's shed: facts about the key are matched by it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub run: String,
    /// Its place in the key flow: issued, in use or ended, since when and by which row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<crate::flow::Flow<crate::flow::key::State>>,
}

/// `proxy.revoke` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct KeyId {
    /// The key's id.
    pub id: String,
}

/// `proxy.relay`'s result: where a machine's agents reach the token proxy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Relay {
    /// The loopback port the machine's relay keeps.
    pub port: u16,
    /// The socket path the next forward binds there.
    pub socket: PathBuf,
}
