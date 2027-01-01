impl shed_record::Record for Setting {
    const NAME: &'static str = "Setting";
    const KEYS: &'static [&'static str] = &["effort", "policy"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<Policy>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "effort", map),
            1 => shed_record::fill(&mut slots.0.1, "policy", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            effort: shed_record::need(slots.0.0, "effort")?,
            policy: shed_record::need(slots.0.1, "policy")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.effort.is_some())
            + usize::from(self.policy.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.effort.is_some() {
            to.serialize_field("effort", &self.effort)?;
        }
        if self.policy.is_some() {
            to.serialize_field("policy", &self.policy)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Setting: write, read);

impl shed_record::Unit for Applied {
    const NAME: &'static str = "Applied";
    const WIRE: &'static [&'static str] = &["live", "restart_needed", "restarted"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Live),
            1 => ::core::option::Option::Some(Self::RestartNeeded),
            2 => ::core::option::Option::Some(Self::Restarted),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Live => (0, "live"),
            Self::RestartNeeded => (1, "restart_needed"),
            Self::Restarted => (2, "restarted"),
        }
    }
}
shed_record::codec!(Applied: write_unit, read_unit);
