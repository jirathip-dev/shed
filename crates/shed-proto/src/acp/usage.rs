#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An ACP session's context window use and cost, as the agent last reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AcpUsage {
    /// Tokens in context.
    pub used: u64,
    /// The context window, in tokens.
    pub size: u64,
    /// The session's total cost so far (`amount`, `currency`), when the agent reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Value>,
    /// The last turn's tokens, when the agent's prompt responses carry them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Tokens>,
    /// The session's tokens over its turns so far, when the agent's prompt responses carry them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<Tokens>,
}

/// Tokens a turn or a session spent, as the agent's prompt responses report them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Tokens {
    /// Input tokens neither read from nor written to the prompt cache.
    pub input: u64,
    /// Input tokens read from the prompt cache.
    pub cache_read: u64,
    /// Input tokens written to the prompt cache.
    pub cache_write: u64,
    /// Output tokens.
    pub output: u64,
}

impl Tokens {
    /// Both counts added up.
    #[must_use]
    pub fn plus(self, o: Self) -> Self {
        Self {
            input: self.input.saturating_add(o.input),
            cache_read: self.cache_read.saturating_add(o.cache_read),
            cache_write: self.cache_write.saturating_add(o.cache_write),
            output: self.output.saturating_add(o.output),
        }
    }

    /// Cache reads as a percentage of all input tokens, or `None` with no input.
    #[must_use]
    pub fn cache_share(&self) -> Option<u64> {
        let all = (self.input.saturating_add(self.cache_read)).saturating_add(self.cache_write);
        self.cache_read.saturating_mul(100).checked_div(all)
    }
}
