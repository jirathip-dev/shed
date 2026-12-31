use serde::{Deserialize, Serialize};
use shed_record::record;

use crate::Policy;

/// An effort and a policy to change to; each left out stays.
#[record(Default, Eq)]
pub struct Setting {
    /// The effort, one of the provider record's `efforts` (or the agent's `thought_level` values when live).
    pub effort: Option<String>,
    /// The policy.
    pub policy: Option<Policy>,
}

/// `acp.set` params.
#[record(Default, Eq, Serialize, Deserialize)]
pub struct SetParams {
    /// The terminal's name.
    pub name: String,
    /// What to change.
    #[serde(flatten)]
    pub to: Setting,
    /// Restart the agent on the same session when a change cannot be made live.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm: bool,
}

/// How `acp.set` made its change.
#[record(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Applied {
    /// Changed on the running agent.
    Live,
    /// Nothing changed: a change needs a restart; call again with `confirm`.
    RestartNeeded,
    /// The agent restarts with the change and loads the same session.
    Restarted,
}
