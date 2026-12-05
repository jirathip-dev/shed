fn proxy_keys(&self) -> Result<Vec<proto::ProxyKey>, Error> {
    typed(self, Method::ProxyKeys, &serde_json::json!({}))
}
