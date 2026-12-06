fn account_rm(&self, provider: &str, name: &str) -> Result<(), Error> {
    unit(self, Method::AccountRm, &account(provider, name))
}
