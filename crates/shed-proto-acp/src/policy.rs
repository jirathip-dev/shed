#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// How an ACP bridge answers the agent's permission requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Record)]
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
