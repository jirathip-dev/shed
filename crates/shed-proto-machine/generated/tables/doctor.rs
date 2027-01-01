impl shed_record::Record for DoctorParams {
    const NAME: &'static str = "DoctorParams";
    const KEYS: &'static [&'static str] = &["machine"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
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
shed_record::codec!(DoctorParams: write, read);

impl shed_record::Unit for CheckStatus {
    const NAME: &'static str = "CheckStatus";
    const WIRE: &'static [&'static str] = &["ok", "warn", "fail"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Ok),
            1 => ::core::option::Option::Some(Self::Warn),
            2 => ::core::option::Option::Some(Self::Fail),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Ok => (0, "ok"),
            Self::Warn => (1, "warn"),
            Self::Fail => (2, "fail"),
        }
    }
}
shed_record::codec!(CheckStatus: write_unit, read_unit);

impl shed_record::Record for DoctorCheck {
    const NAME: &'static str = "DoctorCheck";
    const KEYS: &'static [&'static str] = &["check", "status", "detail"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<CheckStatus>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "check", map),
            1 => shed_record::fill(&mut slots.0.1, "status", map),
            2 => shed_record::fill(&mut slots.0.2, "detail", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            check: shed_record::need(slots.0.0, "check")?,
            status: shed_record::need(slots.0.1, "status")?,
            detail: shed_record::need(slots.0.2, "detail")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("check", &self.check)?;
        to.serialize_field("status", &self.status)?;
        to.serialize_field("detail", &self.detail)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(DoctorCheck: write, read);
