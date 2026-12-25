enum Kind {
    /// ACP: a `question` is no longer open. The answer's values are in no event and no transcript.
    QuestionClosed {
        /// The `question`'s id.
        id: String,
        /// `accept`, `decline` or `cancel` as `acp.answer` said, or `withdrawn`: the turn, the agent or the lane ended
        /// first, or the agent took it back.
        outcome: String,
        /// With `accept`: the ids of the fields that were answered, without their values.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fields: Vec<String>,
    },
}
