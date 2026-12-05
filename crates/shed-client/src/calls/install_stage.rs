fn install_stage(&self, params: &proto::Stage) -> Result<proto::Install, Error> {
    typed(self, Method::InstallStage, params)
}
