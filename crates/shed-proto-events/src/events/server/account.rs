enum Kind {
    /// The terminal runs on an account: from `start`, or after a `limit` on the account it `was` on or the owner's
    /// `account.use`.
    Account {
        /// The account it runs on now.
        account: String,
        /// The account it ran on before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
        /// `start`, `limit` or `owner`.
        why: String,
    },
}
