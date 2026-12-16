fn slot_limits(&self, limits: &proto::SlotLimits) -> Result<(), Error> {
    unit(self, Method::SlotLimits, limits)
}
