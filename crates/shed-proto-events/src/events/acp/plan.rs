enum Kind {
    /// ACP: the agent's plan, as it sent it.
    Plan {
        /// The entries (`content`, `priority`, `status`).
        entries: Vec<serde_json::Value>,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        parent_call: Option<String>,
    },
}
