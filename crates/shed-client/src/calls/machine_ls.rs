fn machines(&self) -> Result<Vec<proto::MachineInfo>, Error> {
    typed(self, Method::MachineLs, &serde_json::Map::new())
}
