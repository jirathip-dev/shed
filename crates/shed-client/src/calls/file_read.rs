fn file_read(&self, params: &proto::FileParams) -> Result<Vec<u8>, Error> {
    typed(self, Method::FileRead, params)
}
