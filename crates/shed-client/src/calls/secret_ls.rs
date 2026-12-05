fn secrets(&self) -> Result<Vec<proto::SavedSecret>, Error> {
    typed(self, Method::SecretLs, &serde_json::json!({}))
}
