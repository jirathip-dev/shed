fn proxy_revoke(&self, id: &str) -> Result<(), Error> {
    unit(
        self,
        Method::ProxyRevoke,
        &proto::KeyId { id: id.to_owned() },
    )
}
