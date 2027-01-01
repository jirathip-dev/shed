impl shed_record::Record for Slot {
    const NAME: &'static str = "Slot";
    const KEYS: &'static [&'static str] = &["kind", "holder", "cmd", "wait_s"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "kind", map),
            1 => shed_record::fill(&mut slots.0.1, "holder", map),
            2 => shed_record::fill(&mut slots.0.2, "cmd", map),
            3 => shed_record::fill(&mut slots.0.3, "wait_s", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            kind: shed_record::need(slots.0.0, "kind")?,
            holder: shed_record::need(slots.0.1, "holder")?,
            cmd: slots.0.2.unwrap_or_default(),
            wait_s: slots.0.3.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("kind", &self.kind)?;
        to.serialize_field("holder", &self.holder)?;
        to.serialize_field("cmd", &self.cmd)?;
        to.serialize_field("wait_s", &self.wait_s)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Slot: write, read);

impl shed_record::Record for Taken {
    const NAME: &'static str = "Taken";
    const KEYS: &'static [&'static str] = &["admitted", "waited_s"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<bool>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "admitted", map),
            1 => shed_record::fill(&mut slots.0.1, "waited_s", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            admitted: shed_record::need(slots.0.0, "admitted")?,
            waited_s: shed_record::need(slots.0.1, "waited_s")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("admitted", &self.admitted)?;
        to.serialize_field("waited_s", &self.waited_s)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Taken: write, read);

impl shed_record::Record for Ticket {
    const NAME: &'static str = "Ticket";
    const KEYS: &'static [&'static str] = &["kind", "holder", "cmd", "since", "running"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "kind", map),
            1 => shed_record::fill(&mut slots.0.1, "holder", map),
            2 => shed_record::fill(&mut slots.0.2, "cmd", map),
            3 => shed_record::fill(&mut slots.0.3, "since", map),
            4 => shed_record::fill(&mut slots.0.4, "running", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            kind: shed_record::need(slots.0.0, "kind")?,
            holder: shed_record::need(slots.0.1, "holder")?,
            cmd: shed_record::need(slots.0.2, "cmd")?,
            since: shed_record::need(slots.0.3, "since")?,
            running: shed_record::need(slots.0.4, "running")?,
        })
    }

    fn count(&self) -> usize {
        5
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("kind", &self.kind)?;
        to.serialize_field("holder", &self.holder)?;
        to.serialize_field("cmd", &self.cmd)?;
        to.serialize_field("since", &self.since)?;
        to.serialize_field("running", &self.running)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Ticket: write, read);

impl shed_record::Record for Slots {
    const NAME: &'static str = "Slots";
    const KEYS: &'static [&'static str] = &["max", "kinds", "line"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u32>,
            ::core::option::Option<BTreeMap<String, u32>>,
            ::core::option::Option<Vec<Ticket>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "max", map),
            1 => shed_record::fill(&mut slots.0.1, "kinds", map),
            2 => shed_record::fill(&mut slots.0.2, "line", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            max: shed_record::need(slots.0.0, "max")?,
            kinds: shed_record::need(slots.0.1, "kinds")?,
            line: shed_record::need(slots.0.2, "line")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("max", &self.max)?;
        to.serialize_field("kinds", &self.kinds)?;
        to.serialize_field("line", &self.line)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Slots: write, read);

impl shed_record::Record for SlotsParams {
    const NAME: &'static str = "SlotsParams";
    const KEYS: &'static [&'static str] = &["machine"];
    const FIELDS: usize = 1;
    const DENY: bool = true;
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
shed_record::codec!(SlotsParams: write, read);

impl shed_record::Record for SlotLimits {
    const NAME: &'static str = "SlotLimits";
    const KEYS: &'static [&'static str] = &["machine", "max", "kinds"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<u32>,
            ::core::option::Option<BTreeMap<String, u32>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "machine", map),
            1 => shed_record::fill(&mut slots.0.1, "max", map),
            2 => shed_record::fill(&mut slots.0.2, "kinds", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            machine: shed_record::need(slots.0.0, "machine")?,
            max: shed_record::need(slots.0.1, "max")?,
            kinds: slots.0.2.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.machine.is_some())
            + usize::from(!BTreeMap::is_empty(&self.kinds))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        to.serialize_field("max", &self.max)?;
        if !BTreeMap::is_empty(&self.kinds) {
            to.serialize_field("kinds", &self.kinds)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SlotLimits: write, read);
