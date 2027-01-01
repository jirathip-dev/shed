impl shed_record::Record for Price {
    const NAME: &'static str = "Price";
    const KEYS: &'static [&'static str] = &["currency", "input", "cache_read", "cache_write", "output"];
    const FIELDS: usize = 5;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<f64>,
            ::core::option::Option<f64>,
            ::core::option::Option<f64>,
            ::core::option::Option<f64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "currency", map),
            1 => shed_record::fill(&mut slots.0.1, "input", map),
            2 => shed_record::fill(&mut slots.0.2, "cache_read", map),
            3 => shed_record::fill(&mut slots.0.3, "cache_write", map),
            4 => shed_record::fill(&mut slots.0.4, "output", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            currency: shed_record::need(slots.0.0, "currency")?,
            input: shed_record::need(slots.0.1, "input")?,
            cache_read: shed_record::need(slots.0.2, "cache_read")?,
            cache_write: shed_record::need(slots.0.3, "cache_write")?,
            output: shed_record::need(slots.0.4, "output")?,
        })
    }

    fn count(&self) -> usize {
        5
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("currency", &self.currency)?;
        to.serialize_field("input", &self.input)?;
        to.serialize_field("cache_read", &self.cache_read)?;
        to.serialize_field("cache_write", &self.cache_write)?;
        to.serialize_field("output", &self.output)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Price: write, read);

impl shed_record::Record for Money {
    const NAME: &'static str = "Money";
    const KEYS: &'static [&'static str] = &["amount", "currency"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<f64>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "amount", map),
            1 => shed_record::fill(&mut slots.0.1, "currency", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            amount: shed_record::need(slots.0.0, "amount")?,
            currency: shed_record::need(slots.0.1, "currency")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("amount", &self.amount)?;
        to.serialize_field("currency", &self.currency)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Money: write, read);

impl shed_record::Unit for Unknown {
    const NAME: &'static str = "Unknown";
    const WIRE: &'static [&'static str] = &["unknown"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Unknown),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Unknown => (0, "unknown"),
        }
    }
}
shed_record::codec!(Unknown: write_unit, read_unit);

impl shed_record::Record for Spend {
    const NAME: &'static str = "Spend";
    const KEYS: &'static [&'static str] = &["month", "tokens", "cost", "source"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Tokens>,
            ::core::option::Option<Cost>,
            ::core::option::Option<SpendSource>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "month", map),
            1 => shed_record::fill(&mut slots.0.1, "tokens", map),
            2 => shed_record::fill(&mut slots.0.2, "cost", map),
            3 => shed_record::fill(&mut slots.0.3, "source", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            month: shed_record::need(slots.0.0, "month")?,
            tokens: shed_record::need(slots.0.1, "tokens")?,
            cost: shed_record::need(slots.0.2, "cost")?,
            source: slots.0.3.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("month", &self.month)?;
        to.serialize_field("tokens", &self.tokens)?;
        to.serialize_field("cost", &self.cost)?;
        to.serialize_field("source", &self.source)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Spend: write, read);

impl shed_record::Unit for SpendSource {
    const NAME: &'static str = "SpendSource";
    const WIRE: &'static [&'static str] = &["usage", "balance"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Usage),
            1 => ::core::option::Option::Some(Self::Balance),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Usage => (0, "usage"),
            Self::Balance => (1, "balance"),
        }
    }
}
shed_record::codec!(SpendSource: write_unit, read_unit);
