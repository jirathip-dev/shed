use serde::{Deserialize, Serialize};

use crate::Policy;

/// An effort and a policy to change to; each left out stays.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Setting {
    /// The effort, one of the provider record's `efforts` (or the agent's `thought_level` values when live).
    pub effort: Option<String>,
    /// The policy.
    pub policy: Option<Policy>,
}

/// `acp.set` params.
#[derive(Debug, Clone, PartialEq, Default, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum Applied {
    /// Changed on the running agent.
    Live,
    /// Nothing changed: a change needs a restart; call again with `confirm`.
    RestartNeeded,
    /// The agent restarts with the change and loads the same session.
    Restarted,
}

shed_record::tables!("set");
