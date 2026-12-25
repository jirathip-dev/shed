fn prompt(&self, name: &str, text: &str) -> Result<(), Error> {
    self.prompt_within(name, text, None)
}

fn prompt_within(&self, name: &str, text: &str, draft_wait: Option<u64>) -> Result<(), Error> {
    to_bridge(
        self,
        name,
        &proto::Input::Prompt(text.to_owned()),
        draft_wait,
    )
}

fn approve(&self, name: &str, option: &str, request: Option<&str>) -> Result<(), Error> {
    let (option, request) = (option.to_owned(), request.map(str::to_owned));
    to_bridge(self, name, &proto::Input::Approve { option, request }, None)
}

fn cancel(&self, name: &str) -> Result<(), Error> {
    to_bridge(self, name, &proto::Input::Cancel, None)
}
