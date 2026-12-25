enum Kind {
    /// ACP: what became of a message `send` with `steer`, one event for each.
    ///
    /// `joined`: the message is part of the running turn, which goes on, and no `turn` event follows. `new_turn`:
    /// no turn could take it, so shed sent it as a prompt, once, and its `turn` event follows. `failed`: `reason`
    /// says why, and shed does not send it again.
    Steer {
        /// The message.
        prompt: String,
        /// The `id` its `send` gave.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// What became of it.
        outcome: shed_proto_acp::SteerOutcome,
        /// With `failed`: why.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
}
