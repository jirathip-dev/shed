fn machine_add(&self, name: &str, target: &str) -> Result<(), Error> {
    let (name, target) = (name.to_owned(), target.to_owned());
    unit(
        self,
        Method::MachineAdd,
        &proto::MachineParams {
            name,
            target,
            ssh_config: None,
        },
    )
}
