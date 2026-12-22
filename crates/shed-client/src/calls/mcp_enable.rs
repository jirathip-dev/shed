fn mcp_enable(&self, name: &str, enabled: bool) -> Result<proto::McpServerInfo, Error> {
    typed(
        self,
        Method::McpEnable,
        &proto::McpEnableParams {
            name: name.to_owned(),
            enabled,
        },
    )
}
