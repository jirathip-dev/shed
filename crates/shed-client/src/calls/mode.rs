fn mode(&self, name: &str, mode: &str) -> Result<(), Error> {
    let (name, mode) = (name.to_owned(), mode.to_owned());
    unit(self, Method::Mode, &proto::ModeParams { name, mode })
}
