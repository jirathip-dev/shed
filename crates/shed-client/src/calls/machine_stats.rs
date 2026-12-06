fn stats(&self, params: &proto::StatsParams) -> Result<proto::MachineStats, Error> {
    typed(self, Method::MachineStats, params)
}
