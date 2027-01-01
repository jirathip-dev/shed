impl shed_record::Unit for FlowName {
    const NAME: &'static str = "FlowName";
    const WIRE: &'static [&'static str] = &["terminal", "link", "machine", "drain", "account", "key"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Terminal),
            1 => ::core::option::Option::Some(Self::Link),
            2 => ::core::option::Option::Some(Self::Machine),
            3 => ::core::option::Option::Some(Self::Drain),
            4 => ::core::option::Option::Some(Self::Account),
            5 => ::core::option::Option::Some(Self::Key),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Terminal => (0, "terminal"),
            Self::Link => (1, "link"),
            Self::Machine => (2, "machine"),
            Self::Drain => (3, "drain"),
            Self::Account => (4, "account"),
            Self::Key => (5, "key"),
        }
    }
}
shed_record::codec!(FlowName: write_unit, read_unit);

impl shed_record::Record for Stuck {
    const NAME: &'static str = "Stuck";
    const KEYS: &'static [&'static str] = &["why", "row", "since"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "why", map),
            1 => shed_record::fill(&mut slots.0.1, "row", map),
            2 => shed_record::fill(&mut slots.0.2, "since", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            why: shed_record::need(slots.0.0, "why")?,
            row: shed_record::need(slots.0.1, "row")?,
            since: shed_record::need(slots.0.2, "since")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("why", &self.why)?;
        to.serialize_field("row", &self.row)?;
        to.serialize_field("since", &self.since)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Stuck: write, read);

impl shed_record::Unit for Mode {
    const NAME: &'static str = "Mode";
    const WIRE: &'static [&'static str] = &["shadow", "drive"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Shadow),
            1 => ::core::option::Option::Some(Self::Drive),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Shadow => (0, "shadow"),
            Self::Drive => (1, "drive"),
        }
    }
}
shed_record::codec!(Mode: write_unit, read_unit);

impl shed_record::Record for ReportParams {
    const NAME: &'static str = "ReportParams";
    const KEYS: &'static [&'static str] = &["since", "machine"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "since", map),
            1 => shed_record::fill(&mut slots.0.1, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            since: slots.0.0.unwrap_or_default(),
            machine: slots.0.1.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        usize::from(self.since.is_some())
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.since.is_some() {
            to.serialize_field("since", &self.since)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ReportParams: write, read);

impl shed_record::Record for Report {
    const NAME: &'static str = "Report";
    const KEYS: &'static [&'static str] = &["build", "since", "flows"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
            ::core::option::Option<Vec<FlowReport>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "build", map),
            1 => shed_record::fill(&mut slots.0.1, "since", map),
            2 => shed_record::fill(&mut slots.0.2, "flows", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            build: shed_record::need(slots.0.0, "build")?,
            since: shed_record::need(slots.0.1, "since")?,
            flows: shed_record::need(slots.0.2, "flows")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("build", &self.build)?;
        to.serialize_field("since", &self.since)?;
        to.serialize_field("flows", &self.flows)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Report: write, read);

impl shed_record::Record for FlowReport {
    const NAME: &'static str = "FlowReport";
    const KEYS: &'static [&'static str] = &["flow", "mode", "subjects", "fired", "never_seen", "unexpected", "stuck"];
    const FIELDS: usize = 7;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<FlowName>,
            ::core::option::Option<Mode>,
            ::core::option::Option<u64>,
            ::core::option::Option<BTreeMap<String, u64>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<BTreeMap<String, u64>>,
            ::core::option::Option<BTreeMap<String, u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "flow", map),
            1 => shed_record::fill(&mut slots.0.1, "mode", map),
            2 => shed_record::fill(&mut slots.0.2, "subjects", map),
            3 => shed_record::fill(&mut slots.0.3, "fired", map),
            4 => shed_record::fill(&mut slots.0.4, "never_seen", map),
            5 => shed_record::fill(&mut slots.0.5, "unexpected", map),
            6 => shed_record::fill(&mut slots.0.6, "stuck", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            flow: shed_record::need(slots.0.0, "flow")?,
            mode: shed_record::need(slots.0.1, "mode")?,
            subjects: shed_record::need(slots.0.2, "subjects")?,
            fired: shed_record::need(slots.0.3, "fired")?,
            never_seen: shed_record::need(slots.0.4, "never_seen")?,
            unexpected: shed_record::need(slots.0.5, "unexpected")?,
            stuck: shed_record::need(slots.0.6, "stuck")?,
        })
    }

    fn count(&self) -> usize {
        7
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("flow", &self.flow)?;
        to.serialize_field("mode", &self.mode)?;
        to.serialize_field("subjects", &self.subjects)?;
        to.serialize_field("fired", &self.fired)?;
        to.serialize_field("never_seen", &self.never_seen)?;
        to.serialize_field("unexpected", &self.unexpected)?;
        to.serialize_field("stuck", &self.stuck)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(FlowReport: write, read);
