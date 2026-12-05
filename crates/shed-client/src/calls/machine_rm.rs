fn machine_rm(&self, name: &str) -> Result<(), Error> {
    unit(self, Method::MachineRm, &target(name))
}
