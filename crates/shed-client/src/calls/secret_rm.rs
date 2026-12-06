fn secret_rm(&self, name: &str) -> Result<(), Error> {
    unit(
        self,
        Method::SecretRm,
        &proto::SecretName {
            name: name.to_owned(),
        },
    )
}
