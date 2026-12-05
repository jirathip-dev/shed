fn exec(&self, params: &proto::ExecParams) -> Result<proto::ExecResult, Error> {
    typed(self, Method::Exec, params)
}
