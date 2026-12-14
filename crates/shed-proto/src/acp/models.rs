#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `models.ls` params: every filter given must match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ModelsParams {
    /// Only this ACP agent id's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Only this account's (by name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl ModelsParams {
    /// Whether `seen` passes every filter.
    #[must_use]
    pub fn keeps(&self, seen: &SeenModels) -> bool {
        self.agent.as_ref().is_none_or(|a| *a == seen.agent)
            && self.account.as_ref().is_none_or(|a| *a == seen.account)
    }
}

/// The models an ACP agent last reported on an account, kept with no session running.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct SeenModels {
    /// The ACP agent id.
    pub agent: String,
    /// The account's name; `default` for a lane run on none.
    pub account: String,
    /// The models as the session reported them, in the agent's order: id and name.
    pub models: Vec<[String; 2]>,
    /// When they were reported, unix milliseconds.
    pub seen: u64,
    /// Seconds since `seen`.
    #[serde(default)]
    pub age_secs: u64,
}
