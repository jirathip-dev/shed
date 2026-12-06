fn upload(&self, params: &proto::UploadParams) -> Result<proto::Upload, Error> {
    typed(self, Method::Upload, params)
}
