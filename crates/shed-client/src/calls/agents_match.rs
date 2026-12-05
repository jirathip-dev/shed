fn matched(&self, id: &str, text: &str) -> Result<proto::Matched, Error> {
    let (id, text) = (id.to_owned(), text.to_owned());
    typed(
        self,
        Method::AgentsMatch,
        &proto::MatchParams {
            id,
            text,
            machine: None,
        },
    )
}
