fn account_use(&self, provider: &str, name: Option<&str>) -> Result<proto::AccountMoves, Error> {
    let (provider, name) = (provider.to_owned(), name.map(str::to_owned));
    typed(
        self,
        Method::AccountUse,
        &proto::AccountUse {
            provider,
            name,
            machine: None,
        },
    )
}
