fn mcp_set(&self, entry: &proto::McpServerEntry) -> Result<proto::McpServerInfo, Error> {
    typed(self, Method::McpSet, entry)
}
