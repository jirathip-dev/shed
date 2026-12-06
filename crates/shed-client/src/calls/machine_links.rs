fn links(&self) -> Result<std::collections::BTreeMap<String, proto::Link>, Error> {
    typed(self, Method::MachineLinks, &serde_json::Map::new())
}
