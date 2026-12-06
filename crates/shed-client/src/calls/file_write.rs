fn file_write(&self, params: &proto::FileParams) -> Result<(), Error> {
    unit(self, Method::FileWrite, params)
}
