enum Kind {
    /// ACP: a permission request was answered (by `shed approve` or the `--policy`).
    Approved {
        /// The chosen option's id.
        option: String,
        /// `judge` when the `judge` policy answered.
        by: Option<String>,
        /// The judge's `allow` or `deny`.
        decision: Option<String>,
        /// The judge's reason, or why it failed.
        reason: Option<String>,
    },
}
