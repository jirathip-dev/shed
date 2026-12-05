fn rm(&self, name: &str) -> Result<proto::TerminalInfo, Error> {
    typed(self, Method::Rm, &target(name))
}

fn close(&self, name: &str) -> Result<(), Error> {
    for method in [Method::Kill, Method::Rm] {
        match unit(self, method, &target(name)) {
            Err(e) if e.code() == Some(proto::ErrorCode::NoSuchTerminal) => return Ok(()),
            done => done?,
        }
    }
    Ok(())
}
