impl shed_record::Record for EventsParams {
    const NAME: &'static str = "EventsParams";
    const KEYS: &'static [&'static str] = &["labels", "since"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "labels", map),
            1 => shed_record::fill(&mut slots.0.1, "since", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            labels: slots.0.0.unwrap_or_default(),
            since: shed_record::need(slots.0.1, "since")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.since.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("labels", &self.labels)?;
        if self.since.is_some() {
            to.serialize_field("since", &self.since)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(EventsParams: write, read);

impl shed_record::Unit for Phase {
    const NAME: &'static str = "Phase";
    const WIRE: &'static [&'static str] = &["spawned", "ready", "prompted", "first_token"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Spawned),
            1 => ::core::option::Option::Some(Self::Ready),
            2 => ::core::option::Option::Some(Self::Prompted),
            3 => ::core::option::Option::Some(Self::FirstToken),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Spawned => (0, "spawned"),
            Self::Ready => (1, "ready"),
            Self::Prompted => (2, "prompted"),
            Self::FirstToken => (3, "first_token"),
        }
    }
}
shed_record::codec!(Phase: write_unit, read_unit);

impl shed_record::Record for ApprovalOption {
    const NAME: &'static str = "ApprovalOption";
    const KEYS: &'static [&'static str] = &["id", "name", "kind"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "kind", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            name: shed_record::need(slots.0.1, "name")?,
            kind: shed_record::need(slots.0.2, "kind")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("name", &self.name)?;
        to.serialize_field("kind", &self.kind)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ApprovalOption: write, read);
