impl shed_record::Record for HandoverCheckParams {
    const NAME: &'static str = "HandoverCheckParams";
    const KEYS: &'static [&'static str] = &["build", "candidate"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<PathBuf>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "build", map),
            1 => shed_record::fill(&mut slots.0.1, "candidate", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            build: shed_record::need(slots.0.0, "build")?,
            candidate: shed_record::need(slots.0.1, "candidate")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("build", &self.build)?;
        to.serialize_field("candidate", &self.candidate)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(HandoverCheckParams: write, read);

impl shed_record::Record for HandoverParams {
    const NAME: &'static str = "HandoverParams";
    const KEYS: &'static [&'static str] = &["build"];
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
            0 => shed_record::fill(&mut slots.0.0, "build", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            build: shed_record::need(slots.0.0, "build")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("build", &self.build)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(HandoverParams: write, read);

impl shed_record::Record for Handover {
    const NAME: &'static str = "Handover";
    const KEYS: &'static [&'static str] = &["from", "to", "terminals"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<usize>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "from", map),
            1 => shed_record::fill(&mut slots.0.1, "to", map),
            2 => shed_record::fill(&mut slots.0.2, "terminals", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            from: shed_record::need(slots.0.0, "from")?,
            to: shed_record::need(slots.0.1, "to")?,
            terminals: shed_record::need(slots.0.2, "terminals")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("from", &self.from)?;
        to.serialize_field("to", &self.to)?;
        to.serialize_field("terminals", &self.terminals)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Handover: write, read);
