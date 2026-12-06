fn kill(&self, name: &str) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Kill, &target(name))
}
