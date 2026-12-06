fn flow_report(&self, params: &proto::ReportParams) -> Result<proto::Report, Error> {
    typed(self, Method::FlowReport, params)
}
