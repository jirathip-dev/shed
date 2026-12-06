fn secret_set(&self, name: &str, value: String) -> Result<(), Error> {
    unit(
        self,
        Method::SecretSet,
        &proto::SecretSet {
            name: name.to_owned(),
            value,
        },
    )
}
