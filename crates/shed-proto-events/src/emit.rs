use serde::{Deserialize, Serialize};
use shed_record::record;

use crate::EventKind;

/// `emit` params.
#[record(Default, Eq, Serialize, Deserialize)]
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
