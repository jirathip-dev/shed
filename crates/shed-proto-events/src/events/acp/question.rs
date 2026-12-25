enum Kind {
    /// ACP: the agent puts a form to a person; `acp.answer` answers it by its `id`. Only a lane that `run` started
    /// with `questions` sends one. While it is open the lane is `blocked` with kind `question`, and the form is in
    /// the session's `questions` too, so a client that connects late finds it there.
    Question(Box<shed_proto_acp::Question>),
}
