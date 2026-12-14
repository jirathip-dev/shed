#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `acp.mode` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ModeParams {
    /// The terminal's name.
    pub name: String,
    /// The mode id, one of the session's `modes`.
    pub mode: String,
}
