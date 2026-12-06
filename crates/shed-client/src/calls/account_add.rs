fn account_add(&self, params: &proto::AccountAdd) -> Result<proto::Account, Error> {
    typed(self, Method::AccountAdd, params)
}
