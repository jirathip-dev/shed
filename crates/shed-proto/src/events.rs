//! The `events` stream: its params and the events it carries.

use std::collections::BTreeMap;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `events` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct EventsParams {
    /// Only events of terminals carrying every one of these labels.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// Replay the kept events whose `seq` is above this one first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
}

/// An event names its terminal, carries its labels and its `parent` (absent without one) and counts up in
/// `seq`; `event` names its kind, each described in `EventKind`.
///
/// An ACP terminal (`shed run --acp`) adds its agent's events, emitted by its bridge. A resumed session's history
/// (`run` with `resume`) comes first, from shed's own transcript, its events marked `"replay": true` so a client
/// does not count them as new; what the agent replays is dropped. An idle agent hibernates (state `hibernated`,
/// its processes stopped); the next send wakes it on the same session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Event {
    /// Counts up from 1 for every event the server emits, so a reconnecting client can ask for what it
    /// missed with `since`; a restarted server goes on past the last count it saved.
    pub seq: u64,
    /// The terminal's name.
    pub name: String,
    /// The terminal's labels.
    pub labels: BTreeMap<String, String>,
    /// The terminal's parent, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// What happened.
    #[serde(flatten)]
    pub kind: EventKind,
    /// ACP: a resumed session's history, replayed from shed's transcript, not a new event.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replay: bool,
}

include!(concat!(env!("OUT_DIR"), "/event_kinds.rs"));

/// A start phase of a [`EventKind::Phase`] event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The agent process started.
    Spawned,
    /// The session takes a prompt.
    Ready,
    /// The prompt was delivered.
    Prompted,
    /// The turn's first output arrived.
    FirstToken,
}

/// One choice of an [`EventKind::ApprovalRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ApprovalOption {
    /// The option id `shed approve` takes.
    pub id: String,
    /// Its label.
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once` or `reject_always`.
    pub kind: String,
}

#[cfg(test)]
mod tests {
    use super::EventKind;
    use serde_json::{Value, json};

    #[test]
    fn a_tool_calls_exit_code_is_optional_both_ways_on_the_wire() -> serde_json::Result<()> {
        let old = json!({"event": "tool_call", "id": "c", "title": "ls", "status": "completed"});
        let decoded: EventKind = serde_json::from_value(old.clone())?;
        assert!(matches!(
            decoded,
            EventKind::ToolCall {
                exit_code: None,
                ..
            }
        ));
        assert_eq!(serde_json::to_value(&decoded)?, old);

        let new = json!({"event": "tool_call", "id": "c", "title": "ls", "status": "failed",
            "exit_code": 2, "a_later_field": true});
        let decoded: EventKind = serde_json::from_value(new)?;
        assert!(matches!(
            decoded,
            EventKind::ToolCall {
                exit_code: Some(2),
                ..
            }
        ));
        let sent: Value = serde_json::to_value(&decoded)?;
        assert_eq!(sent.get("exit_code"), Some(&json!(2)));
        Ok(())
    }
}
