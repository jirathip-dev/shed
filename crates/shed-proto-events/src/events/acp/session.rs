enum Kind {
    /// ACP: the session is ready, or its model or slash commands changed.
    ///
    /// Its `capabilities` says what its agent can do, each flag `true` or `false` where something states it and
    /// absent where nothing does (unknown, never guessed `false`). An ACP session's flags come from its
    /// `initialize` answer and the session, over the provider record's `[capabilities]`; a stream session's come
    /// from the record alone. `images`, `audio` and `embedded_context`: a prompt takes that kind of block
    /// (`promptCapabilities`; else a file goes as a link); `resume`: `run`'s `resume` and a restart load the
    /// session (`loadSession`); `fork`: the session can be forked (`sessionCapabilities.fork`); `close`: `rm` closes the session
    /// at the agent (`sessionCapabilities.close`); `steer`: a message `send` with `steer` joins the running turn
    /// (`_meta.steering.supported`, else the record); `mode`: the session has modes (`modes` in the `session/new` or `session/load` answer); `effort`:
    /// `acp.set` changes the effort (`true` with a `thought_level` option, else the record); `model`:
    /// `acp.model` switches the model (a `model` option); `compact`: `/compact` compacts the context (the slash
    /// commands once the agent sends them, else the record). A method refused for a missing capability names its
    /// flag.
    Session(Box<shed_proto_acp::AcpSession>),
}
