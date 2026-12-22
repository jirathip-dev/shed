fn mcp_list(&self) -> Result<Vec<proto::McpServerInfo>, Error> {
    typed(self, Method::McpList, &serde_json::json!({}))
}
