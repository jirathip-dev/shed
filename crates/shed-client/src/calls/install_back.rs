fn install_back(&self, params: &proto::Dest) -> Result<proto::Install, Error> {
    typed(self, Method::InstallBack, params)
}
