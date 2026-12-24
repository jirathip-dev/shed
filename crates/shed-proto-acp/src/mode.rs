#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// `acp.mode` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ModeParams {
    /// The terminal's name.
    pub name: String,
    /// The mode id, one of the session's `modes`.
    pub mode: String,
}
