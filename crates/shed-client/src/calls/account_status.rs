fn account_status(&self, provider: &str, name: &str) -> Result<proto::Account, Error> {
    typed(self, Method::AccountStatus, &account(provider, name))
}
