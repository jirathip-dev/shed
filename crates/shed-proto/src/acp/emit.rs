#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::EventKind;

/// `emit` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct EmitParams {
    /// The terminal's name.
    pub name: String,
    /// The event.
    #[serde(flatten)]
    pub kind: EventKind,
    /// A resumed session's history, replayed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replay: bool,
}
