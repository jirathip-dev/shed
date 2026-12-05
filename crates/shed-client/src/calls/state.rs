fn state(&self, name: &str, report: &proto::Reported) -> Result<proto::TerminalInfo, Error> {
    let (name, report) = (name.to_owned(), report.clone());
    typed(self, Method::State, &proto::StateParams { name, report })
}
