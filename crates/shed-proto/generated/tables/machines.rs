impl shed_record::Record for LinkInfo {
    const NAME: &'static str = "LinkInfo";
    const KEYS: &'static [&'static str] = &["flow", "last_up", "error", "proxy", "home", "arch", "os", "hello"];
    const FIELDS: usize = 8;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<crate::flow::Flow<crate::flow::Link>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<u16>>,
            ::core::option::Option<Option<PathBuf>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Hello>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "flow", map),
            1 => shed_record::fill(&mut slots.0.1, "last_up", map),
            2 => shed_record::fill(&mut slots.0.2, "error", map),
            3 => shed_record::fill(&mut slots.0.3, "proxy", map),
            4 => shed_record::fill(&mut slots.0.4, "home", map),
            5 => shed_record::fill(&mut slots.0.5, "arch", map),
            6 => shed_record::fill(&mut slots.0.6, "os", map),
            7 => shed_record::fill(&mut slots.0.7, "hello", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            flow: shed_record::need(slots.0.0, "flow")?,
            last_up: shed_record::need(slots.0.1, "last_up")?,
            error: shed_record::need(slots.0.2, "error")?,
            proxy: shed_record::need(slots.0.3, "proxy")?,
            home: shed_record::need(slots.0.4, "home")?,
            arch: shed_record::need(slots.0.5, "arch")?,
            os: shed_record::need(slots.0.6, "os")?,
            hello: shed_record::need(slots.0.7, "hello")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.last_up.is_some())
            + usize::from(self.error.is_some())
            + usize::from(self.proxy.is_some())
            + usize::from(self.home.is_some())
            + usize::from(self.arch.is_some())
            + usize::from(self.os.is_some())
            + usize::from(self.hello.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("flow", &self.flow)?;
        if self.last_up.is_some() {
            to.serialize_field("last_up", &self.last_up)?;
        }
        if self.error.is_some() {
            to.serialize_field("error", &self.error)?;
        }
        if self.proxy.is_some() {
            to.serialize_field("proxy", &self.proxy)?;
        }
        if self.home.is_some() {
            to.serialize_field("home", &self.home)?;
        }
        if self.arch.is_some() {
            to.serialize_field("arch", &self.arch)?;
        }
        if self.os.is_some() {
            to.serialize_field("os", &self.os)?;
        }
        if self.hello.is_some() {
            to.serialize_field("hello", &self.hello)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(LinkInfo: write, read);

impl shed_record::Record for MachineInfo {
    const NAME: &'static str = "MachineInfo";
    const KEYS: &'static [&'static str] = &["name", "target", "ssh_config", "flow", "by", "link"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<std::path::PathBuf>>,
            ::core::option::Option<crate::flow::Flow<crate::flow::Machine>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<LinkInfo>>,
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
            3 => shed_record::fill(&mut slots.0.3, "flow", map),
            4 => shed_record::fill(&mut slots.0.4, "by", map),
            5 => shed_record::fill(&mut slots.0.5, "link", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            target: shed_record::need(slots.0.1, "target")?,
            ssh_config: shed_record::need(slots.0.2, "ssh_config")?,
            flow: shed_record::need(slots.0.3, "flow")?,
            by: shed_record::need(slots.0.4, "by")?,
            link: shed_record::need(slots.0.5, "link")?,
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.ssh_config.is_some())
            + usize::from(self.by.is_some())
            + usize::from(self.link.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("target", &self.target)?;
        if self.ssh_config.is_some() {
            to.serialize_field("ssh_config", &self.ssh_config)?;
        }
        to.serialize_field("flow", &self.flow)?;
        if self.by.is_some() {
            to.serialize_field("by", &self.by)?;
        }
        if self.link.is_some() {
            to.serialize_field("link", &self.link)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(MachineInfo: write, read);
