impl shed_record::Record for ModelsParams {
    const NAME: &'static str = "ModelsParams";
    const KEYS: &'static [&'static str] = &["agent", "account"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "agent", map),
            1 => shed_record::fill(&mut slots.0.1, "account", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            agent: shed_record::need(slots.0.0, "agent")?,
            account: shed_record::need(slots.0.1, "account")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(self.agent.is_some())
            + usize::from(self.account.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.agent.is_some() {
            to.serialize_field("agent", &self.agent)?;
        }
        if self.account.is_some() {
            to.serialize_field("account", &self.account)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ModelsParams: write, read);

impl shed_record::Record for SeenModels {
    const NAME: &'static str = "SeenModels";
    const KEYS: &'static [&'static str] = &["agent", "account", "models", "seen", "age_secs"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Vec<[String; 2]>>,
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
            0 => shed_record::fill(&mut slots.0.0, "agent", map),
            1 => shed_record::fill(&mut slots.0.1, "account", map),
            2 => shed_record::fill(&mut slots.0.2, "models", map),
            3 => shed_record::fill(&mut slots.0.3, "seen", map),
            4 => shed_record::fill(&mut slots.0.4, "age_secs", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            agent: shed_record::need(slots.0.0, "agent")?,
            account: shed_record::need(slots.0.1, "account")?,
            models: shed_record::need(slots.0.2, "models")?,
            seen: shed_record::need(slots.0.3, "seen")?,
            age_secs: slots.0.4.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        5
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("agent", &self.agent)?;
        to.serialize_field("account", &self.account)?;
        to.serialize_field("models", &self.models)?;
        to.serialize_field("seen", &self.seen)?;
        to.serialize_field("age_secs", &self.age_secs)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SeenModels: write, read);
