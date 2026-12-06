enum Kind {
    /// ACP: the agent's plan, as it sent it.
    Plan {
        /// The entries (`content`, `priority`, `status`).
        entries: Vec<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_call: Option<String>,
    },
}
