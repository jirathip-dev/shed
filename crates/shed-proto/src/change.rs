//! The server-wide `changes` stream: accounts, links and secrets, by name only, never a value.

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{AccountState, LinkState};

/// One server-wide change; it names what changed and never carries a token, key or secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// An account appeared.
    AccountAdded {
        /// The record's `agent` name.
        provider: String,
        /// The account's name.
        name: String,
        /// Its state.
        state: AccountState,
    },
    /// An account's state changed: signed in or out, ready, limited or drifted.
    AccountState {
        /// The record's `agent` name.
        provider: String,
        /// The account's name.
        name: String,
        /// Its new state.
        state: AccountState,
    },
    /// An account went.
    AccountRemoved {
        /// The record's `agent` name.
        provider: String,
        /// The account's name.
        name: String,
    },
    /// A machine's link was added (`machine.add`, or the config read again).
    LinkAdded {
        /// The machine.
        machine: String,
        /// Its link's state.
        state: LinkState,
    },
    /// A link went up, down or reconnecting.
    LinkState {
        /// The machine.
        machine: String,
        /// Its link's new state.
        state: LinkState,
    },
    /// A machine's link was removed.
    LinkRemoved {
        /// The machine.
        machine: String,
    },
    /// One of shed's own secrets was saved.
    SecretSet {
        /// The secret's name.
        name: String,
    },
    /// One of shed's own secrets was removed.
    SecretRemoved {
        /// The secret's name.
        name: String,
    },
}
