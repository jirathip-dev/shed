fn account_answer(&self, params: &proto::AccountAnswer) -> Result<(), Error> {
    unit(self, Method::AccountAnswer, params)
}
