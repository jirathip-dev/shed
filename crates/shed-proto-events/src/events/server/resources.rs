enum Kind {
    /// The tree's memory or CPU moved by more than 10 % since the last such event.
    Resources(shed_proto_terminal::Resources),
}
