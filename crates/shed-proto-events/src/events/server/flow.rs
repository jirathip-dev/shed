enum Kind {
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
}
