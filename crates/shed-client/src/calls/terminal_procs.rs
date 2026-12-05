fn procs(&self, name: &str) -> Result<Vec<proto::Proc>, Error> {
    typed(self, Method::TerminalProcs, &target(name))
}
