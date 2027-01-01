impl shed_record::Record for Sandbox {
    const NAME: &'static str = "Sandbox";
    const KEYS: &'static [&'static str] = &["read", "write", "deny", "hosts", "sockets", "mach", "tmp"];
    const FIELDS: usize = 7;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Vec<PathBuf>>,
            ::core::option::Option<Vec<PathBuf>>,
            ::core::option::Option<Vec<PathBuf>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<PathBuf>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<PathBuf>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "read", map),
            1 => shed_record::fill(&mut slots.0.1, "write", map),
            2 => shed_record::fill(&mut slots.0.2, "deny", map),
            3 => shed_record::fill(&mut slots.0.3, "hosts", map),
            4 => shed_record::fill(&mut slots.0.4, "sockets", map),
            5 => shed_record::fill(&mut slots.0.5, "mach", map),
            6 => shed_record::fill(&mut slots.0.6, "tmp", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            read: slots.0.0.unwrap_or_default(),
            write: slots.0.1.unwrap_or_default(),
            deny: slots.0.2.unwrap_or_default(),
            hosts: slots.0.3.unwrap_or_default(),
            sockets: slots.0.4.unwrap_or_default(),
            mach: slots.0.5.unwrap_or_default(),
            tmp: shed_record::need(slots.0.6, "tmp")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(!Vec::is_empty(&self.read))
            + usize::from(!Vec::is_empty(&self.write))
            + usize::from(!Vec::is_empty(&self.deny))
            + usize::from(!Vec::is_empty(&self.hosts))
            + usize::from(!Vec::is_empty(&self.sockets))
            + usize::from(!Vec::is_empty(&self.mach))
            + usize::from(self.tmp.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if !Vec::is_empty(&self.read) {
            to.serialize_field("read", &self.read)?;
        }
        if !Vec::is_empty(&self.write) {
            to.serialize_field("write", &self.write)?;
        }
        if !Vec::is_empty(&self.deny) {
            to.serialize_field("deny", &self.deny)?;
        }
        if !Vec::is_empty(&self.hosts) {
            to.serialize_field("hosts", &self.hosts)?;
        }
        if !Vec::is_empty(&self.sockets) {
            to.serialize_field("sockets", &self.sockets)?;
        }
        if !Vec::is_empty(&self.mach) {
            to.serialize_field("mach", &self.mach)?;
        }
        if self.tmp.is_some() {
            to.serialize_field("tmp", &self.tmp)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Sandbox: write, read);

impl shed_record::Record for SandboxNeeds {
    const NAME: &'static str = "SandboxNeeds";
    const KEYS: &'static [&'static str] = &["tmp_var", "read", "write", "hosts"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "tmp_var", map),
            1 => shed_record::fill(&mut slots.0.1, "read", map),
            2 => shed_record::fill(&mut slots.0.2, "write", map),
            3 => shed_record::fill(&mut slots.0.3, "hosts", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            tmp_var: slots.0.0.unwrap_or(whole.tmp_var),
            read: slots.0.1.unwrap_or(whole.read),
            write: slots.0.2.unwrap_or(whole.write),
            hosts: slots.0.3.unwrap_or(whole.hosts),
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("tmp_var", &self.tmp_var)?;
        to.serialize_field("read", &self.read)?;
        to.serialize_field("write", &self.write)?;
        to.serialize_field("hosts", &self.hosts)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SandboxNeeds: write, read);
