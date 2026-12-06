fn prompt(&self, name: &str, text: &str) -> Result<(), Error> {
    let state = "working".to_owned();
    self.state(
        name,
        &proto::Reported {
            state,
            ..proto::Reported::default()
        },
    )?;
    to_bridge(self, name, &proto::Input::Prompt(text.to_owned()))
}

fn approve(&self, name: &str, option: &str, request: Option<&str>) -> Result<(), Error> {
    let (option, request) = (option.to_owned(), request.map(str::to_owned));
    to_bridge(self, name, &proto::Input::Approve { option, request })
}

fn cancel(&self, name: &str) -> Result<(), Error> {
    to_bridge(self, name, &proto::Input::Cancel)
}
