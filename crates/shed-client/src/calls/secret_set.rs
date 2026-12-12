fn secret_set(&self, scope: Option<&str>, name: &str, value: String) -> Result<(), Error> {
    unit(
        self,
        Method::SecretSet,
        &proto::SecretSet {
            name: name.to_owned(),
            scope: scope.map(str::to_owned),
            value,
        },
    )
}
