enum Kind {
    /// ACP: the account's plan usage, as the agent's own rate-limit report gave it.
    Quota(shed_proto_accounts::Usage),
}
