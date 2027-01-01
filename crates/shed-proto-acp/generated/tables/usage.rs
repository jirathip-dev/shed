impl shed_record::Record for AcpUsage {
    const NAME: &'static str = "AcpUsage";
    const KEYS: &'static [&'static str] = &["used", "size", "cost", "turn", "total"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<Option<Tokens>>,
            ::core::option::Option<Option<Tokens>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "used", map),
            1 => shed_record::fill(&mut slots.0.1, "size", map),
            2 => shed_record::fill(&mut slots.0.2, "cost", map),
            3 => shed_record::fill(&mut slots.0.3, "turn", map),
            4 => shed_record::fill(&mut slots.0.4, "total", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            used: slots.0.0.unwrap_or_default(),
            size: slots.0.1.unwrap_or_default(),
            cost: slots.0.2.unwrap_or_default(),
            turn: slots.0.3.unwrap_or_default(),
            total: slots.0.4.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        usize::from(self.used.is_some())
            + usize::from(self.size.is_some())
            + usize::from(self.cost.is_some())
            + usize::from(self.turn.is_some())
            + usize::from(self.total.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.used.is_some() {
            to.serialize_field("used", &self.used)?;
        }
        if self.size.is_some() {
            to.serialize_field("size", &self.size)?;
        }
        if self.cost.is_some() {
            to.serialize_field("cost", &self.cost)?;
        }
        if self.turn.is_some() {
            to.serialize_field("turn", &self.turn)?;
        }
        if self.total.is_some() {
            to.serialize_field("total", &self.total)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(AcpUsage: write, read);

impl shed_record::Record for Tokens {
    const NAME: &'static str = "Tokens";
    const KEYS: &'static [&'static str] = &["input", "cache_read", "cache_write", "output"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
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
            0 => shed_record::fill(&mut slots.0.0, "input", map),
            1 => shed_record::fill(&mut slots.0.1, "cache_read", map),
            2 => shed_record::fill(&mut slots.0.2, "cache_write", map),
            3 => shed_record::fill(&mut slots.0.3, "output", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            input: shed_record::need(slots.0.0, "input")?,
            cache_read: shed_record::need(slots.0.1, "cache_read")?,
            cache_write: shed_record::need(slots.0.2, "cache_write")?,
            output: shed_record::need(slots.0.3, "output")?,
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("input", &self.input)?;
        to.serialize_field("cache_read", &self.cache_read)?;
        to.serialize_field("cache_write", &self.cache_write)?;
        to.serialize_field("output", &self.output)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Tokens: write, read);
