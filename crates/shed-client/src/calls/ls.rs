fn ls(&self, params: &proto::LsParams) -> Result<Vec<proto::TerminalInfo>, Error> {
    typed(self, Method::Ls, params)
}
