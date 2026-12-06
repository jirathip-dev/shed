fn install_swap(&self, params: &proto::Swap) -> Result<proto::Install, Error> {
    typed(self, Method::InstallSwap, params)
}
