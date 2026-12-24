enum Kind {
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
}
