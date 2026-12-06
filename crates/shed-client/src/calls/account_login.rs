fn account_login(&self, params: &proto::AccountLogin) -> Result<proto::Login, Error> {
    typed(self, Method::AccountLogin, params)
}
