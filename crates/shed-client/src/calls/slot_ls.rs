fn slots(&self, machine: Option<&str>) -> Result<proto::Slots, Error> {
    let machine = machine.map(str::to_owned);
    typed(self, Method::SlotLs, &proto::SlotsParams { machine })
}
