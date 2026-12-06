enum Kind {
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_call: Option<String>,
    },
}
