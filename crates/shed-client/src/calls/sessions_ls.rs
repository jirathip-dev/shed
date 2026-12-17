fn sessions_ls(
    &self,
    params: &proto::SessionsLsParams,
) -> Result<Vec<proto::SessionRecord>, Error> {
    typed(self, Method::SessionsLs, params)
}
