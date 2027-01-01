/// `models.ls` params: every filter given must match.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ModelsParams {
    /// Only this ACP agent id's.
    pub agent: Option<String>,
    /// Only this account's (by name).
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
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
    #[cfg_attr(feature = "schema", serde(default))]
    pub age_secs: u64,
}

shed_record::tables!("models");
