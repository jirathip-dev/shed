fn wait(&self, params: &proto::WaitParams) -> Result<proto::WaitResult, Error> {
    typed(self, Method::Wait, params)
}

fn wait_state(&self, name: &str, until: &[&str], secs: f64) -> Result<proto::WaitResult, Error> {
    let (name, until) = (name.to_owned(), names(until));
    let timeout = Some(secs);
    self.wait(&proto::WaitParams {
        name,
        until,
        timeout,
        ..proto::WaitParams::default()
    })
}

fn wait_output(&self, name: &str, pattern: &str, secs: f64) -> Result<proto::WaitResult, Error> {
    let (name, output) = (name.to_owned(), Some(pattern.to_owned()));
    let timeout = Some(secs);
    self.wait(&proto::WaitParams {
        name,
        output,
        timeout,
        ..proto::WaitParams::default()
    })
}

fn ready(&self, name: &str, secs: f64) -> Result<proto::AcpSession, Error> {
    let done = self.wait_output(name, "ACP session ready", secs)?;
    let outcome = done.outcome;
    let why = || Error::Bad(format!("{name}: no ACP session ({outcome:?})"));
    done.terminal.session.ok_or_else(why)
}
