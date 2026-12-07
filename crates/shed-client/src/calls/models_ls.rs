fn models(&self, params: &proto::ModelsParams) -> Result<Vec<proto::SeenModels>, Error> {
    typed(self, Method::ModelsLs, params)
}
