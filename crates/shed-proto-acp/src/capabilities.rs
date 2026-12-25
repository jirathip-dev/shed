#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// What a session's agent can do. Each flag is `true` or `false` where the ACP handshake, the session or the
/// provider record's `[capabilities]` states it, and absent where none does: absent is unknown, never `false`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Record)]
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
    /// `send`'s `steer`: a message sent during a turn joins the running turn (ACP `_meta.steering.supported`).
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

impl Capabilities {
    #[must_use]
    pub(crate) fn is_unknown(&self) -> bool {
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
