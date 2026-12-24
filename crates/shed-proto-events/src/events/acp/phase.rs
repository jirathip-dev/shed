enum Kind {
    /// A start phase of the terminal's session, sent only when its driver observes it.
    ///
    /// On ACP and stream terminals: `spawned` (the agent process started), `ready` (it takes a prompt: ACP once
    /// the handshake and session are done, stream at the agent's init line), then in each turn `prompted` (ACP
    /// when the prompt is sent, stream when the agent echoes it) and `first_token` (ACP and stream: the turn's
    /// first text, tool call or plan). A phase its driver does not observe is never sent, nor guessed: a PTY
    /// terminal sends none, its spawn being its `started` event, as shed sees no prompt or turn there.
    Phase {
        /// Which phase.
        phase: crate::Phase,
        /// When shed saw it, in milliseconds since the Unix epoch.
        at_ms: u64,
    },
}
