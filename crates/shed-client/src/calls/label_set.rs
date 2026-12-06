fn label_set(&self, name: &str, labels: &[&str]) -> Result<proto::TerminalInfo, Error> {
    let (name, labels) = (name.to_owned(), names(labels));
    typed(
        self,
        Method::LabelSet,
        &proto::LabelSetParams { name, labels },
    )
}
