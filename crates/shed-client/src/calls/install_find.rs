fn install_find(&self, params: &proto::Source) -> Result<proto::Release, Error> {
    typed(self, Method::InstallFind, params)
}
