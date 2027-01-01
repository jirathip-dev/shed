impl shed_record::Record for ProxyKey {
    const NAME: &'static str = "ProxyKey";
    const KEYS: &'static [&'static str] = &["id", "terminal", "provider", "account", "created", "run", "flow"];
    const FIELDS: usize = 7;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<shed_proto_flow::flow::Flow<shed_proto_flow::flow::key::State>>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "terminal", map),
            2 => shed_record::fill(&mut slots.0.2, "provider", map),
            3 => shed_record::fill(&mut slots.0.3, "account", map),
            4 => shed_record::fill(&mut slots.0.4, "created", map),
            5 => shed_record::fill(&mut slots.0.5, "run", map),
            6 => shed_record::fill(&mut slots.0.6, "flow", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            terminal: shed_record::need(slots.0.1, "terminal")?,
            provider: shed_record::need(slots.0.2, "provider")?,
            account: shed_record::need(slots.0.3, "account")?,
            created: shed_record::need(slots.0.4, "created")?,
            run: slots.0.5.unwrap_or_default(),
            flow: shed_record::need(slots.0.6, "flow")?,
        })
    }

    fn count(&self) -> usize {
        5
            + usize::from(!String::is_empty(&self.run))
            + usize::from(self.flow.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("terminal", &self.terminal)?;
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("account", &self.account)?;
        to.serialize_field("created", &self.created)?;
        if !String::is_empty(&self.run) {
            to.serialize_field("run", &self.run)?;
        }
        if self.flow.is_some() {
            to.serialize_field("flow", &self.flow)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ProxyKey: write, read);

impl shed_record::Record for KeyId {
    const NAME: &'static str = "KeyId";
    const KEYS: &'static [&'static str] = &["id"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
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
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(KeyId: write, read);

impl shed_record::Record for Relay {
    const NAME: &'static str = "Relay";
    const KEYS: &'static [&'static str] = &["port", "socket"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u16>,
            ::core::option::Option<PathBuf>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "port", map),
            1 => shed_record::fill(&mut slots.0.1, "socket", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            port: shed_record::need(slots.0.0, "port")?,
            socket: shed_record::need(slots.0.1, "socket")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("port", &self.port)?;
        to.serialize_field("socket", &self.socket)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Relay: write, read);
