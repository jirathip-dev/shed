fn run(&self, params: &proto::RunParams) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Run, params)
}
