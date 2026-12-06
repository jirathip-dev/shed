fn emit(&self, params: &proto::EmitParams) -> Result<(), Error> {
    unit(self, Method::Emit, params)
}
