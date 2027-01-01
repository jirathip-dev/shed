impl shed_record::Record for SessionRecord {
    const NAME: &'static str = "SessionRecord";
    const KEYS: &'static [&'static str] = &["id", "agent", "cwd", "title", "updated", "turns", "labels", "source", "transcript", "tools", "no_default_mcp"];
    const FIELDS: usize = 11;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<PathBuf>,
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<PathBuf>>,
            ::core::option::Option<Option<shed_tools::Tools>>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "agent", map),
            2 => shed_record::fill(&mut slots.0.2, "cwd", map),
            3 => shed_record::fill(&mut slots.0.3, "title", map),
            4 => shed_record::fill(&mut slots.0.4, "updated", map),
            5 => shed_record::fill(&mut slots.0.5, "turns", map),
            6 => shed_record::fill(&mut slots.0.6, "labels", map),
            7 => shed_record::fill(&mut slots.0.7, "source", map),
            8 => shed_record::fill(&mut slots.0.8, "transcript", map),
            9 => shed_record::fill(&mut slots.0.9, "tools", map),
            10 => shed_record::fill(&mut slots.0.10, "no_default_mcp", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            agent: shed_record::need(slots.0.1, "agent")?,
            cwd: shed_record::need(slots.0.2, "cwd")?,
            title: shed_record::need(slots.0.3, "title")?,
            updated: shed_record::need(slots.0.4, "updated")?,
            turns: shed_record::need(slots.0.5, "turns")?,
            labels: slots.0.6.unwrap_or_default(),
            source: shed_record::need(slots.0.7, "source")?,
            transcript: shed_record::need(slots.0.8, "transcript")?,
            tools: shed_record::need(slots.0.9, "tools")?,
            no_default_mcp: slots.0.10.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        6
            + usize::from(!BTreeMap::is_empty(&self.labels))
            + usize::from(self.source.is_some())
            + usize::from(self.transcript.is_some())
            + usize::from(self.tools.is_some())
            + usize::from(!std::ops::Not::not(&self.no_default_mcp))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("agent", &self.agent)?;
        to.serialize_field("cwd", &self.cwd)?;
        to.serialize_field("title", &self.title)?;
        to.serialize_field("updated", &self.updated)?;
        to.serialize_field("turns", &self.turns)?;
        if !BTreeMap::is_empty(&self.labels) {
            to.serialize_field("labels", &self.labels)?;
        }
        if self.source.is_some() {
            to.serialize_field("source", &self.source)?;
        }
        if self.transcript.is_some() {
            to.serialize_field("transcript", &self.transcript)?;
        }
        if self.tools.is_some() {
            to.serialize_field("tools", &self.tools)?;
        }
        if !std::ops::Not::not(&self.no_default_mcp) {
            to.serialize_field("no_default_mcp", &self.no_default_mcp)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SessionRecord: write, read);

impl shed_record::Record for SessionsLsParams {
    const NAME: &'static str = "SessionsLsParams";
    const KEYS: &'static [&'static str] = &["agent", "labels", "source"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "agent", map),
            1 => shed_record::fill(&mut slots.0.1, "labels", map),
            2 => shed_record::fill(&mut slots.0.2, "source", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            agent: shed_record::need(slots.0.0, "agent")?,
            labels: slots.0.1.unwrap_or_default(),
            source: shed_record::need(slots.0.2, "source")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.agent.is_some())
            + usize::from(!BTreeMap::is_empty(&self.labels))
            + usize::from(self.source.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.agent.is_some() {
            to.serialize_field("agent", &self.agent)?;
        }
        if !BTreeMap::is_empty(&self.labels) {
            to.serialize_field("labels", &self.labels)?;
        }
        if self.source.is_some() {
            to.serialize_field("source", &self.source)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SessionsLsParams: write, read);
