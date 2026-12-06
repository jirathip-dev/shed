fn read(&self, params: &proto::ReadParams) -> Result<proto::ReadResult, Error> {
    typed(self, Method::Read, params)
}

fn screen(&self, name: &str) -> Result<String, Error> {
    let name = name.to_owned();
    let params = proto::ReadParams {
        name,
        ..proto::ReadParams::default()
    };
    Ok(self.read(&params)?.text)
}
