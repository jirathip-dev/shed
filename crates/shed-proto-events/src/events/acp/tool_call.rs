enum Kind {
    /// ACP: a tool call started or changed.
    ToolCall {
        /// The agent's tool call id.
        id: String,
        /// What the tool does, in the agent's words.
        title: String,
        /// `pending`, `in_progress`, `completed` or `failed`.
        status: String,
        /// ACP's tool kind (`read`, `edit`, `execute`, …), when the agent sends one.
        kind: Option<String>,
        /// The paths ACP's `locations` name in this update.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        locations: Vec<std::path::PathBuf>,
        /// ACP's `rawInput` in this update, left out over 4 KiB.
        raw_input: Option<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        parent_call: Option<String>,
        /// The command's exit code, on a command's (`execute`) `completed` or `failed` update.
        exit_code: Option<i32>,
        /// What the command printed, on the same update, when the agent gives it. Only sent live: a transcript, so
        /// `read` and a resumed session's history, does not have it.
        output: Option<crate::ToolOutput>,
    },
}
