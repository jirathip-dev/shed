impl shed_record::Record for ProxyParams {
    const NAME: &'static str = "ProxyParams";
    const KEYS: &'static [&'static str] = &["terminal", "server"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "terminal", map),
            1 => shed_record::fill(&mut slots.0.1, "server", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
            server: shed_record::need(slots.0.1, "server")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("terminal", &self.terminal)?;
        to.serialize_field("server", &self.server)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ProxyParams: write, read);

impl shed_record::Record for McpEnableParams {
    const NAME: &'static str = "McpEnableParams";
    const KEYS: &'static [&'static str] = &["name", "enabled"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "enabled", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            enabled: shed_record::need(slots.0.1, "enabled")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("enabled", &self.enabled)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(McpEnableParams: write, read);

impl shed_record::Record for McpRemoveParams {
    const NAME: &'static str = "McpRemoveParams";
    const KEYS: &'static [&'static str] = &["name"];
    const FIELDS: usize = 1;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(McpRemoveParams: write, read);
