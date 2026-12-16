//! Heavy-command slots: each machine's line of tickets, a slot held by the connection that took it.

use std::collections::BTreeMap;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `slot.take` params and `exec`'s `slot`: a ticket for one heavy command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// The command's kind (`build`, `test`), the caller's name for it.
    pub kind: String,
    /// Who waits or runs (a lane's key).
    pub holder: String,
    /// The command, shown in `slot.ls`.
    #[serde(default)]
    pub cmd: String,
    /// Seconds to wait for a slot before answering `admitted: false`.
    #[serde(default)]
    pub wait_s: u64,
}

/// `slot.take` result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Taken {
    /// The slot is held until the connection closes or `slot.free`; false: `wait_s` passed first.
    pub admitted: bool,
    /// Seconds spent in the line.
    pub waited_s: u64,
}

/// One ticket in the line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Ticket {
    /// The command's kind.
    pub kind: String,
    /// Who waits or runs.
    pub holder: String,
    /// The command.
    pub cmd: String,
    /// When it joined the line, or was admitted once running (unix seconds).
    pub since: u64,
    /// Admitted: it holds a slot.
    pub running: bool,
}

/// `slot.ls` result: the limits and the line, running first, then waiting in order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Slots {
    /// How many run at once.
    pub max: u32,
    /// How many of a kind run at once; a kind not named has only `max`.
    pub kinds: BTreeMap<String, u32>,
    /// The tickets.
    pub line: Vec<Ticket>,
}

/// `slot.ls` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SlotsParams {
    /// The line on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// `slot.limits` params, kept in `slots.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SlotLimits {
    /// Set them on this machine, over its held link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// How many run at once.
    pub max: u32,
    /// How many of a kind run at once.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, u32>,
}

impl Default for SlotLimits {
    fn default() -> Self {
        Self {
            machine: None,
            max: 3,
            kinds: BTreeMap::new(),
        }
    }
}
