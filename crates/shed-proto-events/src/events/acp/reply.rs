enum Kind {
    /// ACP: the turn ended.
    Reply {
        /// The agent's whole reply text.
        text: String,
        /// Why it ended: `end_turn`, `max_tokens`, `max_turn_requests`, `refusal` or `cancelled`.
        stop_reason: String,
    },
}
