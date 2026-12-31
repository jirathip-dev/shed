enum Kind {
    /// ACP: a chunk of the agent's reply.
    Text {
        /// The chunk.
        text: String,
        /// The id of the tool call this runs under (a subagent's work); left out at the top level.
        parent_call: Option<String>,
    },
}
