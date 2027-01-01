impl shed_record::Record for WaitParams {
    const NAME: &'static str = "WaitParams";
    const KEYS: &'static [&'static str] = &["name", "children", "until", "kind", "output", "timeout"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<Children>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<f64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "children", map),
            2 => shed_record::fill(&mut slots.0.2, "until", map),
            3 => shed_record::fill(&mut slots.0.3, "kind", map),
            4 => shed_record::fill(&mut slots.0.4, "output", map),
            5 => shed_record::fill(&mut slots.0.5, "timeout", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            children: shed_record::need(slots.0.1, "children")?,
            until: slots.0.2.unwrap_or_default(),
            kind: shed_record::need(slots.0.3, "kind")?,
            output: shed_record::need(slots.0.4, "output")?,
            timeout: shed_record::need(slots.0.5, "timeout")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.children.is_some())
            + usize::from(self.kind.is_some())
            + usize::from(self.output.is_some())
            + usize::from(self.timeout.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.children.is_some() {
            to.serialize_field("children", &self.children)?;
        }
        to.serialize_field("until", &self.until)?;
        if self.kind.is_some() {
            to.serialize_field("kind", &self.kind)?;
        }
        if self.output.is_some() {
            to.serialize_field("output", &self.output)?;
        }
        if self.timeout.is_some() {
            to.serialize_field("timeout", &self.timeout)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(WaitParams: write, read);

impl shed_record::Unit for Children {
    const NAME: &'static str = "Children";
    const WIRE: &'static [&'static str] = &["all", "any"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::All),
            1 => ::core::option::Option::Some(Self::Any),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::All => (0, "all"),
            Self::Any => (1, "any"),
        }
    }
}
shed_record::codec!(Children: write_unit, read_unit);

impl shed_record::Unit for WaitOutcome {
    const NAME: &'static str = "WaitOutcome";
    const WIRE: &'static [&'static str] = &["matched", "exited", "timeout"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Matched),
            1 => ::core::option::Option::Some(Self::Exited),
            2 => ::core::option::Option::Some(Self::Timeout),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Matched => (0, "matched"),
            Self::Exited => (1, "exited"),
            Self::Timeout => (2, "timeout"),
        }
    }
}
shed_record::codec!(WaitOutcome: write_unit, read_unit);

impl shed_record::Record for WaitResult {
    const NAME: &'static str = "WaitResult";
    const KEYS: &'static [&'static str] = &["outcome", "terminal"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<WaitOutcome>,
            ::core::option::Option<TerminalInfo>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "outcome", map),
            1 => shed_record::fill(&mut slots.0.1, "terminal", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            outcome: shed_record::need(slots.0.0, "outcome")?,
            terminal: shed_record::need(slots.0.1, "terminal")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("outcome", &self.outcome)?;
        to.serialize_field("terminal", &self.terminal)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(WaitResult: write, read);
