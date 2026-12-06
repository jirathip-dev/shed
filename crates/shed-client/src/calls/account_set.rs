fn account_set(&self, params: &proto::AccountSet) -> Result<proto::Account, Error> {
    typed(self, Method::AccountSet, params)
}
