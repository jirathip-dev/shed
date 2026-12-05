fn model(&self, name: &str, model: &str) -> Result<(), Error> {
    let (name, model) = (name.to_owned(), model.to_owned());
    unit(self, Method::Model, &proto::ModelParams { name, model })
}
