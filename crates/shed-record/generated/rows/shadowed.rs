use serde::{Deserialize, Serialize};

pub type Result = u8;

#[cfg_attr(false, record)]
#[derive(Debug, Default, PartialEq)]
pub struct Option {
    pub of: Result,
}

#[cfg_attr(false, record)]
#[derive(Debug, Default, PartialEq)]
pub struct Plain {
    pub std: ::std::option::Option<u32>,
    pub core: ::core::option::Option<Mood>,
    #[cfg_attr(false, null)]
    pub own: Option,
}

#[cfg_attr(false, record)]
#[derive(Debug, PartialEq)]
pub enum Mood {
    Up,
    Down,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Tagged {
    Ended { #[serde(skip_serializing_if = "::core::option::Option::is_none")] code: ::std::option::Option<i32> },
}

impl shed_record::Record for Option {
    const NAME: &'static str = "Option";
    const KEYS: &'static [&'static str] = &["of"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Result>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "of", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            of: shed_record::need(slots.0.0, "of")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("of", &self.of)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Option: write, read);

impl shed_record::Record for Plain {
    const NAME: &'static str = "Plain";
    const KEYS: &'static [&'static str] = &["std", "core", "own"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<::std::option::Option<u32>>,
            ::core::option::Option<::core::option::Option<Mood>>,
            ::core::option::Option<Option>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "std", map),
            1 => shed_record::fill(&mut slots.0.1, "core", map),
            2 => shed_record::fill(&mut slots.0.2, "own", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            std: shed_record::need(slots.0.0, "std")?,
            core: shed_record::need(slots.0.1, "core")?,
            own: shed_record::need(slots.0.2, "own")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.std.is_some())
            + usize::from(self.core.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.std.is_some() {
            to.serialize_field("std", &self.std)?;
        }
        if self.core.is_some() {
            to.serialize_field("core", &self.core)?;
        }
        to.serialize_field("own", &self.own)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Plain: write, read);

impl shed_record::Unit for Mood {
    const NAME: &'static str = "Mood";
    const WIRE: &'static [&'static str] = &["Up", "Down"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Up),
            1 => ::core::option::Option::Some(Self::Down),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Up => (0, "Up"),
            Self::Down => (1, "Down"),
        }
    }
}
shed_record::codec!(Mood: write_unit, read_unit);
