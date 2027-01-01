impl shed_record::Record for Agent {
    const NAME: &'static str = "Agent";
    const KEYS: &'static [&'static str] = &["id", "version", "distribution", "cmd", "name", "icon"];
    const FIELDS: usize = 6;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "version", map),
            2 => shed_record::fill(&mut slots.0.2, "distribution", map),
            3 => shed_record::fill(&mut slots.0.3, "cmd", map),
            4 => shed_record::fill(&mut slots.0.4, "name", map),
            5 => shed_record::fill(&mut slots.0.5, "icon", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            version: shed_record::need(slots.0.1, "version")?,
            distribution: shed_record::need(slots.0.2, "distribution")?,
            cmd: shed_record::need(slots.0.3, "cmd")?,
            name: shed_record::need(slots.0.4, "name")?,
            icon: shed_record::need(slots.0.5, "icon")?,
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.name.is_some())
            + usize::from(self.icon.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("version", &self.version)?;
        to.serialize_field("distribution", &self.distribution)?;
        to.serialize_field("cmd", &self.cmd)?;
        if self.name.is_some() {
            to.serialize_field("name", &self.name)?;
        }
        if self.icon.is_some() {
            to.serialize_field("icon", &self.icon)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Agent: write, read);

impl shed_record::Record for AgentInfo {
    const NAME: &'static str = "AgentInfo";
    const KEYS: &'static [&'static str] = &["id", "name", "icon", "source", "provider", "installed", "medians"];
    const FIELDS: usize = 7;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Provider>>,
            ::core::option::Option<Option<Agent>>,
            ::core::option::Option<Option<Medians>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "icon", map),
            3 => shed_record::fill(&mut slots.0.3, "source", map),
            4 => shed_record::fill(&mut slots.0.4, "provider", map),
            5 => shed_record::fill(&mut slots.0.5, "installed", map),
            6 => shed_record::fill(&mut slots.0.6, "medians", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            name: shed_record::need(slots.0.1, "name")?,
            icon: shed_record::need(slots.0.2, "icon")?,
            source: shed_record::need(slots.0.3, "source")?,
            provider: shed_record::need(slots.0.4, "provider")?,
            installed: shed_record::need(slots.0.5, "installed")?,
            medians: shed_record::need(slots.0.6, "medians")?,
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.name.is_some())
            + usize::from(self.icon.is_some())
            + usize::from(self.medians.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        if self.name.is_some() {
            to.serialize_field("name", &self.name)?;
        }
        if self.icon.is_some() {
            to.serialize_field("icon", &self.icon)?;
        }
        to.serialize_field("source", &self.source)?;
        to.serialize_field("provider", &self.provider)?;
        to.serialize_field("installed", &self.installed)?;
        if self.medians.is_some() {
            to.serialize_field("medians", &self.medians)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AgentInfo: write, read);

impl shed_record::Record for Medians {
    const NAME: &'static str = "Medians";
    const KEYS: &'static [&'static str] = &["sessions", "ready_ms", "first_token_ms"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "sessions", map),
            1 => shed_record::fill(&mut slots.0.1, "ready_ms", map),
            2 => shed_record::fill(&mut slots.0.2, "first_token_ms", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            sessions: shed_record::need(slots.0.0, "sessions")?,
            ready_ms: shed_record::need(slots.0.1, "ready_ms")?,
            first_token_ms: shed_record::need(slots.0.2, "first_token_ms")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("sessions", &self.sessions)?;
        to.serialize_field("ready_ms", &self.ready_ms)?;
        to.serialize_field("first_token_ms", &self.first_token_ms)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Medians: write, read);

impl shed_record::Record for AgentsParams {
    const NAME: &'static str = "AgentsParams";
    const KEYS: &'static [&'static str] = &["machine"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            machine: shed_record::need(slots.0.0, "machine")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AgentsParams: write, read);

impl shed_record::Record for MatchParams {
    const NAME: &'static str = "MatchParams";
    const KEYS: &'static [&'static str] = &["id", "text", "machine"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "text", map),
            2 => shed_record::fill(&mut slots.0.2, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            text: shed_record::need(slots.0.1, "text")?,
            machine: shed_record::need(slots.0.2, "machine")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("text", &self.text)?;
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(MatchParams: write, read);

impl shed_record::Record for Matched {
    const NAME: &'static str = "Matched";
    const KEYS: &'static [&'static str] = &["limit", "resets", "auth"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "limit", map),
            1 => shed_record::fill(&mut slots.0.1, "resets", map),
            2 => shed_record::fill(&mut slots.0.2, "auth", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            limit: shed_record::need(slots.0.0, "limit")?,
            resets: shed_record::need(slots.0.1, "resets")?,
            auth: shed_record::need(slots.0.2, "auth")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("limit", &self.limit)?;
        to.serialize_field("resets", &self.resets)?;
        to.serialize_field("auth", &self.auth)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Matched: write, read);

impl shed_record::Record for AgentsInstall {
    const NAME: &'static str = "AgentsInstall";
    const KEYS: &'static [&'static str] = &["id", "registry"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "registry", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            registry: shed_record::need(slots.0.1, "registry")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.registry.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        if self.registry.is_some() {
            to.serialize_field("registry", &self.registry)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AgentsInstall: write, read);
