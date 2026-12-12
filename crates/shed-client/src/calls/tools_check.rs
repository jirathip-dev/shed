fn tools_check(&self, params: &proto::CheckParams) -> Result<proto::CheckReply, Error> {
    typed(self, Method::ToolsCheck, params)
}
