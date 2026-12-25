fn answer(&self, params: &proto::AnswerParams) -> Result<(), Error> {
    unit(self, Method::Answer, params)
}
