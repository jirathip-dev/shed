//! The server-wide `changes` stream: accounts, links and secrets, by name only, never a value.

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use shed_proto_flow::flow::{Link, account::State as AccountFlow};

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
        /// Its flow state.
        state: AccountFlow,
    },
    /// An account's flow state changed: `signed_out`, `signed_in`, `at_limit` or `switched`.
    AccountState {
        /// The record's `agent` name.
        provider: String,
        /// The account's name.
        name: String,
        /// Its new flow state.
        state: AccountFlow,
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
        /// Its link's flow state.
        state: Link,
    },
    /// A link's flow state changed: `down`, `reconnecting`, `up`, `slow` or `hung`.
    LinkState {
        /// The machine.
        machine: String,
        /// Its link's new flow state.
        state: Link,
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
