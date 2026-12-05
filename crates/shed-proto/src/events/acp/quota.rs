enum Kind {
    /// ACP: the account's plan usage, as the agent's own rate-limit report gave it.
    Quota(crate::Usage),
}
