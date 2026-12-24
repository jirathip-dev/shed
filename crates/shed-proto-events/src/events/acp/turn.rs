enum Kind {
    /// ACP: a prompt started a turn.
    Turn {
        /// The prompt text.
        prompt: String,
        /// The bridge's to the server: the agent's own pids as the turn began; never in the event stream.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        agent: Vec<i32>,
    },
}
