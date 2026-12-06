fn send(&self, params: &proto::SendParams) -> Result<(), Error> {
    unit(self, Method::Send, params)
}
