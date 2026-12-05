fn agents(&self) -> Result<Vec<proto::AgentInfo>, Error> {
    typed(self, Method::Agents, &serde_json::Map::new())
}
