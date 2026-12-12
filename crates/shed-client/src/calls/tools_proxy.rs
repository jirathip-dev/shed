fn tools_proxy(&self, terminal: &str, server: &str) -> Result<proto::Server, Error> {
    let params = proto::ProxyParams {
        terminal: terminal.to_owned(),
        server: server.to_owned(),
    };
    typed(self, Method::ToolsProxy, &params)
}
