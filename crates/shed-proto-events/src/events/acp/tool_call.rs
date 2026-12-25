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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        /// The paths ACP's `locations` name in this update.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        locations: Vec<std::path::PathBuf>,
        /// ACP's `rawInput` in this update, left out over 4 KiB.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raw_input: Option<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_call: Option<String>,
        /// The command's exit code, on a command's (`execute`) `completed` or `failed` update.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit_code: Option<i32>,
        /// What the command printed, on the same update, when the agent gives it. Only sent live: a transcript, so
        /// `read` and a resumed session's history, does not have it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<crate::ToolOutput>,
    },
}
