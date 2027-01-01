impl shed_record::Record for MachineParams {
    const NAME: &'static str = "MachineParams";
    const KEYS: &'static [&'static str] = &["name", "target", "ssh_config"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<PathBuf>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "target", map),
            2 => shed_record::fill(&mut slots.0.2, "ssh_config", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            target: shed_record::need(slots.0.1, "target")?,
            ssh_config: shed_record::need(slots.0.2, "ssh_config")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.ssh_config.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("target", &self.target)?;
        if self.ssh_config.is_some() {
            to.serialize_field("ssh_config", &self.ssh_config)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(MachineParams: write, read);
