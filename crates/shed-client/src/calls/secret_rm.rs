fn secret_rm(&self, scope: Option<&str>, name: &str) -> Result<(), Error> {
    unit(
        self,
        Method::SecretRm,
        &proto::SecretName {
            name: name.to_owned(),
            scope: scope.map(str::to_owned),
        },
    )
}
