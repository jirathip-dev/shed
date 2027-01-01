impl shed_record::Record for Calls {
    const NAME: &'static str = "Calls";
    const KEYS: &'static [&'static str] = &["mcp", "run_title", "subjects"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Option<McpTitle>>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "mcp", map),
            1 => shed_record::fill(&mut slots.0.1, "run_title", map),
            2 => shed_record::fill(&mut slots.0.2, "subjects", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            mcp: slots.0.0.unwrap_or(whole.mcp),
            run_title: slots.0.1.unwrap_or(whole.run_title),
            subjects: slots.0.2.unwrap_or(whole.subjects),
        })
    }

    fn count(&self) -> usize {
        usize::from(self.mcp.is_some())
            + usize::from(!std::ops::Not::not(&self.run_title))
            + usize::from(!std::ops::Not::not(&self.subjects))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.mcp.is_some() {
            to.serialize_field("mcp", &self.mcp)?;
        }
        if !std::ops::Not::not(&self.run_title) {
            to.serialize_field("run_title", &self.run_title)?;
        }
        if !std::ops::Not::not(&self.subjects) {
            to.serialize_field("subjects", &self.subjects)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Calls: write, read);

impl shed_record::Unit for Class {
    const NAME: &'static str = "Class";
    const WIRE: &'static [&'static str] = &["read", "edit", "run", "search", "fetch", "tool", "other"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Read),
            1 => ::core::option::Option::Some(Self::Edit),
            2 => ::core::option::Option::Some(Self::Run),
            3 => ::core::option::Option::Some(Self::Search),
            4 => ::core::option::Option::Some(Self::Fetch),
            5 => ::core::option::Option::Some(Self::Tool),
            6 => ::core::option::Option::Some(Self::Other),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Read => (0, "read"),
            Self::Edit => (1, "edit"),
            Self::Run => (2, "run"),
            Self::Search => (3, "search"),
            Self::Fetch => (4, "fetch"),
            Self::Tool => (5, "tool"),
            Self::Other => (6, "other"),
        }
    }
}
shed_record::codec!(Class: write_unit, read_unit);
