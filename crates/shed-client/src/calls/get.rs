fn get(&self, name: &str) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Get, &target(name))
}
