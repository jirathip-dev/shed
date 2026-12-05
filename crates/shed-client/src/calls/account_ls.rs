fn accounts(&self, provider: Option<&str>) -> Result<Vec<proto::Account>, Error> {
    let provider = provider.map(str::to_owned);
    typed(
        self,
        Method::AccountLs,
        &proto::AccountsParams {
            provider,
            machine: None,
        },
    )
}
