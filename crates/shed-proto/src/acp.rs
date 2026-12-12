//! An ACP terminal's session, usage and the methods its bridge calls.

use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{EventKind, Policy};

/// An ACP terminal's agent session, as its bridge last reported it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The current mode, when the agent offers modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The modes `acp.mode` switches to, in the agent's order: id, name and description.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<[String; 3]>,
    /// The current effort: the agent's `thought_level` option, else `run`'s `effort`.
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

/// What a session's agent can do. Each flag is `true` or `false` where the ACP handshake, the session or the
/// provider record's `[capabilities]` states it, and absent where none does: absent is unknown, never `false`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(default)]
pub struct Capabilities {
    /// A prompt takes images (ACP `promptCapabilities.image`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<bool>,
    /// A prompt takes audio (ACP `promptCapabilities.audio`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<bool>,
    /// A prompt takes embedded resources (ACP `promptCapabilities.embeddedContext`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedded_context: Option<bool>,
    /// `run`'s `resume` and a restart load the session (ACP `agentCapabilities.loadSession`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<bool>,
    /// The session can be forked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork: Option<bool>,
    /// `rm` closes the session at the agent (ACP `sessionCapabilities.close`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close: Option<bool>,
    /// A message sent during a turn joins the running turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steer: Option<bool>,
    /// The session has modes to switch between (ACP `modes` in the session's answer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<bool>,
    /// `acp.set` changes the effort.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<bool>,
    /// `acp.model` switches the model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<bool>,
    /// The agent compacts its context on `/compact`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact: Option<bool>,
    /// The agent loads MCP servers at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<bool>,
    /// The agent takes an http MCP server as it is (ACP `mcpCapabilities.http`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_http: Option<bool>,
    /// The agent takes an sse MCP server as it is (ACP `mcpCapabilities.sse`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_sse: Option<bool>,
}

/// An ACP session's completed turns and where their time went, measured by shed from the agent's stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct TurnTime {
    /// The agent generating: streaming its reply and thoughts, with no tool call running and nothing waiting.
    pub generating_ms: u64,
    /// A tool call running, from its start to its end.
    pub tools_ms: u64,
    /// A permission request or a usage limit holding the turn.
    pub waiting_ms: u64,
    /// Output tokens per generating second, when the turns carry token counts and generating time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_rate: Option<u64>,
}

impl Capabilities {
    #[must_use]
    fn is_unknown(&self) -> bool {
        *self == Self::default()
    }

    /// Each flag `self` knows, else `below`'s.
    #[must_use]
    pub fn over(self, below: Self) -> Self {
        Self {
            images: self.images.or(below.images),
            audio: self.audio.or(below.audio),
            embedded_context: self.embedded_context.or(below.embedded_context),
            resume: self.resume.or(below.resume),
            fork: self.fork.or(below.fork),
            close: self.close.or(below.close),
            steer: self.steer.or(below.steer),
            mode: self.mode.or(below.mode),
            effort: self.effort.or(below.effort),
            model: self.model.or(below.model),
            compact: self.compact.or(below.compact),
            mcp: self.mcp.or(below.mcp),
            mcp_http: self.mcp_http.or(below.mcp_http),
            mcp_sse: self.mcp_sse.or(below.mcp_sse),
        }
    }
}

impl AcpSession {
    /// Whether the prompt cache is likely still warm at `now` (unix seconds), or `None` with no turn or lifetime.
    #[must_use]
    pub fn cache_warm(&self, now: u64) -> Option<bool> {
        Some(now.saturating_sub(self.turn_ended?) < self.cache_lifetime?)
    }
}

/// A session shed ran, `sessions/<id>.json` beside the state file: `agents sessions` lists these, `run
/// --resume <id>` continues one. Its transcript is `sessions/<id>.jsonl`; in a file name each byte of `id`
/// outside `[A-Za-z0-9._-]` is `%XX`. Kept `keep_days` of `[sessions]` in the config file days (else
/// `$SHED_SESSIONS_KEEP`, else 30) after its last turn; `rm` of its terminal deletes both at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct SessionRecord {
    /// The agent's session id.
    pub id: String,
    /// The agent id of `run --acp`.
    pub agent: String,
    /// The folder it ran in.
    pub cwd: PathBuf,
    /// The first prompt's first line, at most 80 characters.
    pub title: String,
    /// When its last turn ended, else when it started, unix seconds.
    pub updated: u64,
    /// How many turns it has had.
    pub turns: u64,
    /// Its terminal's labels: those of `run`, then each `label.set`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    /// Its terminal's `source`, the server's stamp at `run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The transcript's path; filled in by `agents sessions`, not stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<PathBuf>,
}

/// `sessions.ls` params: every filter given must match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct SessionsLsParams {
    /// Only sessions of this agent id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Only sessions carrying every one of these labels.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    /// Only sessions of this `source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl SessionsLsParams {
    /// Whether `record` passes every filter.
    #[must_use]
    pub fn keeps(&self, record: &SessionRecord) -> bool {
        self.agent.as_ref().is_none_or(|a| *a == record.agent)
            && (self.source.as_ref()).is_none_or(|s| record.source.as_ref() == Some(s))
            && (self.labels.iter()).all(|(k, v)| record.labels.get(k) == Some(v))
    }
}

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

/// `emit` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct EmitParams {
    /// The terminal's name.
    pub name: String,
    /// The event.
    #[serde(flatten)]
    pub kind: EventKind,
    /// A resumed session's history, replayed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replay: bool,
}

/// `acp.model` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ModelParams {
    /// The terminal's name.
    pub name: String,
    /// The model id, one of the session's `models`.
    pub model: String,
}

/// `acp.mode` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ModeParams {
    /// The terminal's name.
    pub name: String,
    /// The mode id, one of the session's `modes`.
    pub mode: String,
}

/// An effort and a policy to change to; each left out stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Setting {
    /// The effort, one of the provider record's `efforts` (or the agent's `thought_level` values when live).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
}

/// `acp.set` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Applied {
    /// Changed on the running agent.
    Live,
    /// Nothing changed: a change needs a restart; call again with `confirm`.
    RestartNeeded,
    /// The agent restarts with the change and loads the same session.
    Restarted,
}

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
