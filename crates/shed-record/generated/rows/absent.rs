use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Ended { n: u8, #[serde(skip_serializing_if = "::core::option::Option::is_none")] code: Option<i32> },
    Renamed { #[serde(skip_serializing_if = "::core::option::Option::is_none")] r#in: Option<i32>, out: Vec<u8> },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Marked {
    Held {
        #[cfg_attr(false, null)]
        #[doc = "Its code, or `null`."]
        code: Option<i32>,
        #[doc = "Not `#[cfg_attr(false, null)]`."]
        #[serde(skip_serializing_if = "::core::option::Option::is_none")]
        note: std::option::Option<String>,
    },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    #[cfg_attr(false, null)]
    /// Its code, or `null`.
    #[doc = "As the program said it."]
    pub code: Option<i32>,
    #[serde(skip_serializing_if = "::core::option::Option::is_none")]
    pub(crate) a_field_whose_type_stands_on_a_line_of_its_own_as_it_is_too_long:
        Option<std::collections::BTreeMap<String, Vec<Option<std::path::PathBuf>>>>,
}

#[cfg_attr(false, record)]
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    #[cfg_attr(false, null)]
    #[doc = "Its code, or `null`: one, two."]
    pub code: Option<i32>,
    /// Its note.
    pub note: Option<String>,
}

impl shed_record::Record for Kept {
    const NAME: &'static str = "Kept";
    const KEYS: &'static [&'static str] = &["code", "note"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<i32>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "code", map),
            1 => shed_record::fill(&mut slots.0.1, "note", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            code: shed_record::need(slots.0.0, "code")?,
            note: shed_record::need(slots.0.1, "note")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.note.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("code", &self.code)?;
        if self.note.is_some() {
            to.serialize_field("note", &self.note)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Kept: write, read);
