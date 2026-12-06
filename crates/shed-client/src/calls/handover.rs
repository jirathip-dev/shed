fn handover(&self, params: &proto::HandoverParams) -> Result<proto::Handover, Error> {
    typed(self, Method::Handover, params)
}
