use serde::{Deserialize, Serialize};
use shed_proto_terminal::Cursor;

use crate::EventKind;

/// `read` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadResult {
    /// Plain text, one line per row, trailing blanks dropped.
    pub text: String,
    /// With `events`: the transcript's events, in order.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub events: Vec<Logged>,
    /// Where this read ends: the next `read`'s `since`.
    pub cursor: Cursor,
    /// With `since`: lines that scrolled off after it but are no longer kept.
    pub lost: Option<u64>,
    /// With `since`: the screen changed, and `text` ends with it.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub changed: bool,
}

/// One event of an ACP terminal's transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Logged {
    /// Its place in the transcript, from 1.
    pub seq: u64,
    /// The event.
    #[serde(flatten)]
    pub kind: EventKind,
}

shed_record::tables!("read");
