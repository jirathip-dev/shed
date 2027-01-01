/// What an [`Event`] reports; the `event` field names it.
#[derive(Debug, Clone, PartialEq, Default, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum EventKind {
    /// The terminal runs on an account: from `start`, or after a `limit` on the account it `was` on or the owner's
    /// `account.use`.
    Account {
        /// The account it runs on now.
        account: String,
        /// Which account of that name it is, by shed's own id; absent for one from before ids and for a lane on a VM.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        account_id: Option<String>,
        /// The account it ran on before.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        was: Option<String>,
        /// `start`, `limit` or `owner`.
        why: String,
    },
    /// The program exited by itself.
    Exited {
        /// The exit status (128 + N for signal N).
        #[cfg_attr(false, null)]
        code: Option<i32>,
    },
    /// The subject's flow moved: a terminal's from `running` to `done`, and so on. `name` is the subject.
    Flow {
        /// The flow.
        flow: shed_proto_flow::flow::FlowName,
        /// The run's id, for a terminal.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
        /// The state before.
        from: String,
        /// The state after.
        to: String,
        /// The fact that moved it.
        fact: String,
        /// The row that fired.
        row: String,
    },
    /// `kill` ended the process tree.
    Killed,
    /// `label.set` changed the labels; the event's `labels` are the new ones.
    Labels,
    /// Before the start, the record's stale lock was removed from the agent's config folder.
    LockCleared {
        /// The lock's path.
        path: std::path::PathBuf,
        /// Its size in bytes.
        size: u64,
        /// Seconds since its last change.
        age_secs: u64,
    },
    /// The process tree passed its memory limit.
    #[serde(rename = "mem-limit")]
    MemLimit {
        /// The limit, in MB.
        limit_mb: u64,
        /// The process over it: the largest the agent started, or the agent's own when it started none.
        process: String,
        /// Its memory, in MB.
        rss_mb: u64,
        /// `kernel` (the terminal's scope) or `shed` (the sampler) ended it; `none`: the agent's own, only reported.
        ended_by: String,
    },
    /// The tree's memory or CPU moved by more than 10 % since the last such event.
    Resources(shed_proto_terminal::Resources),
    /// The program started (`run`, or a kept terminal back after a server restart).
    #[default]
    Started,
    /// The reported state changed.
    State(Box<shed_proto_terminal::Reported>),
    /// A row's time ran out after shed's retries: the subject's `flow.stuck` stays set until it moves. `name` is the subject.
    Stuck {
        /// The flow.
        flow: shed_proto_flow::flow::FlowName,
        /// The run's id, for a terminal.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
        /// The state it is stuck in.
        state: String,
        /// The row whose time ran out.
        row: String,
        /// The row's `or`.
        why: String,
        /// The tries shed made.
        tries: u8,
    },
    /// ACP: the agent asks to run a tool; `shed approve` answers with one option.
    ApprovalRequest {
        /// The request's id, which `shed approve --request` names.
        #[serde(default)]
        id: String,
        /// The tool call's title.
        tool: String,
        /// The choices.
        options: Vec<crate::ApprovalOption>,
        /// ACP's `toolCall` as the agent sent it, without `content`.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        call: Option<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        parent_call: Option<String>,
    },
    /// ACP: a permission request was answered (by `shed approve` or the `--policy`).
    Approved {
        /// The chosen option's id.
        option: String,
        /// `judge` when the `judge` policy answered.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        by: Option<String>,
        /// The judge's `allow` or `deny`.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        decision: Option<String>,
        /// The judge's reason, or why it failed.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        reason: Option<String>,
    },
    /// ACP: the session's mode changed.
    Mode {
        /// The mode id.
        mode: String,
    },
    /// A start phase of the terminal's session, sent only when its driver observes it.
    ///
    /// On ACP and stream terminals: `spawned` (the agent process started), `ready` (it takes a prompt: ACP once
    /// the handshake and session are done, stream at the agent's init line), then in each turn `prompted` (ACP
    /// when the prompt is sent, stream when the agent echoes it) and `first_token` (ACP and stream: the turn's
    /// first text, tool call or plan). A phase its driver does not observe is never sent, nor guessed: a PTY
    /// terminal sends none, its spawn being its `started` event, as shed sees no prompt or turn there.
    Phase {
        /// Which phase.
        phase: crate::Phase,
        /// When shed saw it, in milliseconds since the Unix epoch.
        at_ms: u64,
    },
    /// ACP: the agent's plan, as it sent it.
    Plan {
        /// The entries (`content`, `priority`, `status`).
        entries: Vec<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        parent_call: Option<String>,
    },
    /// ACP: the agent puts a form to a person; `acp.answer` answers it by its `id`. Only a lane that `run` started
    /// with `questions` sends one. While it is open the lane is `blocked` with kind `question`, and the form is in
    /// the session's `questions` too, so a client that connects late finds it there.
    Question(Box<shed_proto_acp::Question>),
    /// ACP: a `question` is no longer open. The answer's values are in no event and no transcript.
    QuestionClosed {
        /// The `question`'s id.
        id: String,
        /// `accept`, `decline` or `cancel` as `acp.answer` said, or `withdrawn`: the turn, the agent or the lane ended
        /// first, or the agent took it back.
        outcome: String,
        /// With `accept`: the ids of the fields that were answered, without their values.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fields: Vec<String>,
    },
    /// ACP: the account's plan usage, as the agent's own rate-limit report gave it.
    Quota(shed_proto_accounts::Usage),
    /// ACP: the turn ended.
    Reply {
        /// The agent's whole reply text.
        text: String,
        /// Why it ended: `end_turn`, `max_tokens`, `max_turn_requests`, `refusal` or `cancelled`.
        stop_reason: String,
    },
    /// ACP: the session is ready, or its model or slash commands changed.
    ///
    /// Its `capabilities` says what its agent can do, each flag `true` or `false` where something states it and
    /// absent where nothing does (unknown, never guessed `false`). An ACP session's flags come from its
    /// `initialize` answer and the session, over the provider record's `[capabilities]`; a stream session's come
    /// from the record alone. `images`, `audio` and `embedded_context`: a prompt takes that kind of block
    /// (`promptCapabilities`; else a file goes as a link); `resume`: `run`'s `resume` and a restart load the
    /// session (`loadSession`); `fork`: the session can be forked (`sessionCapabilities.fork`); `close`: `rm` closes the session
    /// at the agent (`sessionCapabilities.close`); `steer`: a message `send` with `steer` joins the running turn
    /// (`_meta.steering.supported`, else the record); `mode`: the session has modes (`modes` in the `session/new` or `session/load` answer); `effort`:
    /// `acp.set` changes the effort (`true` with a `thought_level` option, else the record); `model`:
    /// `acp.model` switches the model (a `model` option); `compact`: `/compact` compacts the context (the slash
    /// commands once the agent sends them, else the record). A method refused for a missing capability names its
    /// flag.
    Session(Box<shed_proto_acp::AcpSession>),
    /// ACP: what became of a message `send` with `steer`, one event for each.
    ///
    /// `joined`: the message is part of the running turn, which goes on, and no `turn` event follows. `new_turn`:
    /// no turn could take it, so shed sent it as a prompt, once, and its `turn` event follows. `failed`: `reason`
    /// says why, and shed does not send it again. A plain prompt that shed took and could not deliver gets a `failed`
    /// one too, without an `id`.
    Steer {
        /// The message.
        prompt: String,
        /// The `id` its `send` gave.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        id: Option<String>,
        /// What became of it.
        outcome: shed_proto_acp::SteerOutcome,
        /// With `failed`: why.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        reason: Option<String>,
    },
    /// ACP: a chunk of the agent's reply.
    Text {
        /// The chunk.
        text: String,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        parent_call: Option<String>,
    },
    /// ACP: a tool call started or changed.
    ToolCall {
        /// The agent's tool call id.
        id: String,
        /// What the tool does, in the agent's words.
        title: String,
        /// `pending`, `in_progress`, `completed` or `failed`.
        status: String,
        /// ACP's tool kind (`read`, `edit`, `execute`, …), when the agent sends one.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        kind: Option<String>,
        /// The paths ACP's `locations` name in this update.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        locations: Vec<std::path::PathBuf>,
        /// ACP's `rawInput` in this update, left out over 4 KiB.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        raw_input: Option<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        parent_call: Option<String>,
        /// The command's exit code, on a command's (`execute`) `completed` or `failed` update.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        exit_code: Option<i32>,
        /// What the command printed, on the same update, when the agent gives it. Only sent live: a transcript, so
        /// `read` and a resumed session's history, does not have it.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        output: Option<crate::ToolOutput>,
    },
    /// The way from a cloud lane's machine to the model broke, works again, or is lost, which ends the lane.
    ///
    /// The agent of a cloud lane reaches its model through a tunnel to this host. shed asks the machine every 30 s
    /// whether it still does, and sends an event only when that changed, never with an address or an account.
    Tunnel {
        /// What became of it.
        state: crate::TunnelState,
        /// How it broke; absent on `restored`.
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        why: Option<crate::TunnelBreak>,
        /// When shed saw it, in milliseconds since the Unix epoch.
        at_ms: u64,
    },
    /// ACP: a prompt started a turn.
    Turn {
        /// The prompt text.
        prompt: String,
        /// The bridge's to the server: the agent's own pids as the turn began; never in the event stream.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        agent: Vec<i32>,
    },
    /// ACP: the agent's context window use and cost changed (`usage_update`).
    Usage(shed_proto_acp::AcpUsage),
}

impl EventKind {
    /// One of the ACP events `emit` takes.
    #[must_use]
    pub fn is_acp(&self) -> bool {
        matches!(self, Self::ApprovalRequest { .. } | Self::Approved { .. } | Self::Mode { .. } | Self::Phase { .. } | Self::Plan { .. } | Self::Question { .. } | Self::QuestionClosed { .. } | Self::Quota { .. } | Self::Reply { .. } | Self::Session { .. } | Self::Steer { .. } | Self::Text { .. } | Self::ToolCall { .. } | Self::Tunnel { .. } | Self::Turn { .. } | Self::Usage { .. })
    }
}
