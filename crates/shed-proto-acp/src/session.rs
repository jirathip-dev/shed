#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde_json::Value;
use shed_record::Record;

use crate::{AcpUsage, Capabilities, Policy, Question};

/// An ACP terminal's agent session, as its bridge last reported it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AcpSession {
    /// The agent's session id, for `run --acp … --resume`.
    pub id: String,
    /// How the lane talks to its agent: `acp`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub driver: String,
    /// The current model, when the agent offers models.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The models `acp.model` switches to: id and name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<[String; 2]>,
    /// The exact model id of the agent's latest reply, as the provider writes it; absent when not known, never the picked `model`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_used: Option<String>,
    /// The current mode, when the agent offers modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The modes `acp.mode` switches to, in the agent's order: id, name and description.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<[String; 3]>,
    /// The current effort: what the agent's `thought_level` option reads once `run`'s `effort` is set in it, else `run`'s `effort`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Whether `acp.set` changes the effort live (the agent offers a `thought_level` option), not by a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub effort_live: bool,
    /// The current policy, how the lane answers permission requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
    /// Whether `acp.set` changes the policy live (the ACP driver: the bridge answers), not by a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub policy_live: bool,
    /// Whether the lane lets its agent ask a person questions (`run`'s `questions`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub takes_questions: bool,
    /// The forms that wait for `acp.answer`, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Question>,
    /// The `run`'s `mcp_servers`, each env and header value as `***`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<Value>,
    /// The agent's slash commands (a prompt `/name …` runs one): name, description, input hint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<[String; 3]>,
    /// The agent's last `usage_update`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<AcpUsage>,
    /// When the last turn ended, unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_ended: Option<u64>,
    /// The prompt cache's likely lifetime on this login in seconds, from the provider record's `cache`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_lifetime: Option<u64>,
    /// While idle, `warm` or `cold`: what the prompt cache likely is, by the idle time against `cache_lifetime`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_likely: Option<String>,
    /// Milliseconds from `run` to the session being ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_ms: Option<u64>,
    /// Milliseconds from the first prompt to the first chunk of its reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_token_ms: Option<u64>,
    /// The turns shed counted and timed from the session's stream, once a turn has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<AcpStats>,
    /// What the session's agent can do; a flag neither the agent nor its provider record states is absent.
    #[serde(default, skip_serializing_if = "Capabilities::is_unknown")]
    pub capabilities: Capabilities,
}

/// An ACP session's completed turns and where their time went, measured by shed from the agent's stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AcpStats {
    /// Prompt turns completed this session.
    pub turns: u64,
    /// The last turn's time.
    pub turn: TurnTime,
    /// The time over the session's turns.
    pub total: TurnTime,
}

/// Where a turn's time went, in milliseconds, and how fast the agent wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct TurnTime {
    /// The agent generating: streaming its reply and thoughts, with no tool call running and nothing waiting.
    pub generating_ms: u64,
    /// A tool call running, from its start to its end.
    pub tools_ms: u64,
    /// A permission request, a question or a usage limit holding the turn.
    pub waiting_ms: u64,
    /// Output tokens per generating second, when the turns carry token counts and generating time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_rate: Option<u64>,
}

impl AcpSession {
    /// Whether the prompt cache is likely still warm at `now` (unix seconds), or `None` with no turn or lifetime.
    #[must_use]
    pub fn cache_warm(&self, now: u64) -> Option<bool> {
        Some(now.saturating_sub(self.turn_ended?) < self.cache_lifetime?)
    }
}
