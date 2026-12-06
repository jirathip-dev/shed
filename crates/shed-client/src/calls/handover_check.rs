fn handover_check(&self, params: &proto::HandoverCheckParams) -> Result<proto::Handover, Error> {
    typed(self, Method::HandoverCheck, params)
}
