impl shed_record::Record for SecretSet {
    const NAME: &'static str = "SecretSet";
    const KEYS: &'static [&'static str] = &["name", "scope", "value"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "scope", map),
            2 => shed_record::fill(&mut slots.0.2, "value", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            scope: slots.0.1.unwrap_or_default(),
            value: shed_record::need(slots.0.2, "value")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.scope.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.scope.is_some() {
            to.serialize_field("scope", &self.scope)?;
        }
        to.serialize_field("value", &self.value)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SecretSet: write, read);

impl shed_record::Record for SecretName {
    const NAME: &'static str = "SecretName";
    const KEYS: &'static [&'static str] = &["name", "scope"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "scope", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            scope: shed_record::need(slots.0.1, "scope")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.scope.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.scope.is_some() {
            to.serialize_field("scope", &self.scope)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SecretName: write, read);

impl shed_record::Record for SavedSecret {
    const NAME: &'static str = "SavedSecret";
    const KEYS: &'static [&'static str] = &["name", "saved_at"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "saved_at", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            saved_at: shed_record::need(slots.0.1, "saved_at")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.saved_at.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.saved_at.is_some() {
            to.serialize_field("saved_at", &self.saved_at)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SavedSecret: write, read);
