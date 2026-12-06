fn install_ls(&self, params: &proto::Dest) -> Result<proto::Install, Error> {
    typed(self, Method::InstallLs, params)
}
