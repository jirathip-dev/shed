use std::path::PathBuf;

/// A per-run key of the token proxy; never the key itself.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub run: String,
    /// Its place in the key flow: issued, in use or ended, since when and by which row.
    pub flow: Option<shed_proto_flow::flow::Flow<shed_proto_flow::flow::key::State>>,
}

/// `proxy.revoke` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct KeyId {
    /// The key's id.
    pub id: String,
}

/// `proxy.relay`'s result: where a machine's agents reach the token proxy.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Relay {
    /// The loopback port the machine's relay keeps.
    pub port: u16,
    /// The socket path the next forward binds there.
    pub socket: PathBuf,
}

shed_record::tables!("proxy");
