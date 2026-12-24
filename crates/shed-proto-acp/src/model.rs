#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// `acp.model` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ModelParams {
    /// The terminal's name.
    pub name: String,
    /// The model id, one of the session's `models`.
    pub model: String,
}
