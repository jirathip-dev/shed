enum Kind {
    /// ACP: the agent's context window use and cost changed (`usage_update`).
    Usage(crate::AcpUsage),
}
