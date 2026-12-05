fn keys(&self, name: &str, keys: &[&str]) -> Result<(), Error> {
    let (name, keys) = (name.to_owned(), names(keys));
    unit(self, Method::Keys, &proto::KeysParams { name, keys })
}
