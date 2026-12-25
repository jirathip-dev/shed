fn mcp_remove(&self, name: &str) -> Result<(), Error> {
    unit(
        self,
        Method::McpRemove,
        &proto::McpRemoveParams {
            name: name.to_owned(),
        },
    )
}
