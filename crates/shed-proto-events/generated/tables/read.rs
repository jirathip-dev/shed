impl shed_record::Record for ReadResult {
    const NAME: &'static str = "ReadResult";
    const KEYS: &'static [&'static str] = &["text", "events", "cursor", "lost", "changed"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<Logged>>,
            ::core::option::Option<Cursor>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "text", map),
            1 => shed_record::fill(&mut slots.0.1, "events", map),
            2 => shed_record::fill(&mut slots.0.2, "cursor", map),
            3 => shed_record::fill(&mut slots.0.3, "lost", map),
            4 => shed_record::fill(&mut slots.0.4, "changed", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            text: shed_record::need(slots.0.0, "text")?,
            events: slots.0.1.unwrap_or_default(),
            cursor: shed_record::need(slots.0.2, "cursor")?,
            lost: shed_record::need(slots.0.3, "lost")?,
            changed: slots.0.4.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(!Vec::is_empty(&self.events))
            + usize::from(self.lost.is_some())
            + usize::from(!std::ops::Not::not(&self.changed))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("text", &self.text)?;
        if !Vec::is_empty(&self.events) {
            to.serialize_field("events", &self.events)?;
        }
        to.serialize_field("cursor", &self.cursor)?;
        if self.lost.is_some() {
            to.serialize_field("lost", &self.lost)?;
        }
        if !std::ops::Not::not(&self.changed) {
            to.serialize_field("changed", &self.changed)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ReadResult: write, read);
