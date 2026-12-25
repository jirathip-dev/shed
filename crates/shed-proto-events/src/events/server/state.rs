enum Kind {
    /// The reported state changed.
    State(Box<shed_proto_terminal::Reported>),
}
