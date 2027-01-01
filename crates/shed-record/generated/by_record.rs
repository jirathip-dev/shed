use std::collections::BTreeMap;


fn four() -> u8 {
    4
}

impl Default for Whole {
    fn default() -> Self {
        Self {
            size: 7,
            words: vec!["w".to_owned()],
            end: None,
        }
    }
}

#[cfg_attr(false, record)]
#[derive(Debug, Default)]
pub struct Plain {
    name: String,
    #[cfg_attr(false, null)]
    note: Option<String>,
    live: bool,
    kind: Option<Mood>,
    list: Vec<u16>,
    flag: bool,
    four: u8,
    r#type: BTreeMap<String, f64>,
    #[cfg_attr(false, null)]
    a: Option<u8>,
    #[cfg_attr(false, null)]
    b: Option<u8>,
    #[cfg_attr(false, null)]
    c: Option<u8>,
    #[cfg_attr(false, null)]
    d: Option<u8>,
    #[cfg_attr(false, null)]
    e: Option<u8>,
    #[cfg_attr(false, null)]
    f: Option<u8>,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub struct Strict {
    one: i64,
    #[cfg_attr(false, null)]
    two: Option<Whole>,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub struct Whole {
    size: u32,
    words: Vec<String>,
    end: Option<f64>,
}

#[cfg_attr(false, record)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mood {
    AtRest,
    Up,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub enum Dashed {
    OneTwo,
    Three,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub enum Lower {
    OneTwo,
    Three,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub enum AsIs {
    OneTwo,
    Three,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub struct Unnamed {
    one: u8,
    two: u8,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub struct Aliased {
    one: u8,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub struct Apart {
    one: u8,
    two: u8,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub enum Blank {
    Empty,
    Full,
}

#[cfg_attr(false, record)]
#[derive(Debug)]
pub struct Literals {
    tag: [u8; "tag".len()],
    lines: [u8; "a  b
        c"
    .len()],
}
impl shed_record::Record for Plain {
    const NAME: &'static str = "Plain";
    const KEYS: &'static [&'static str] = &["name", "note", "live", "kind", "list", "flag", "four", "type", "a", "b", "c", "d", "e", "f", "kindOf"];
    const FIELDS: usize = 14;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<Mood>>,
            ::core::option::Option<Vec<u16>>,
            ::core::option::Option<bool>,
            ::core::option::Option<u8>,
            ::core::option::Option<BTreeMap<String, f64>>,
            ::core::option::Option<Option<u8>>,
            ::core::option::Option<Option<u8>>,
            ::core::option::Option<Option<u8>>,
            ::core::option::Option<Option<u8>>,
        ),
        (
            ::core::option::Option<Option<u8>>,
            ::core::option::Option<Option<u8>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "note", map),
            2 => shed_record::fill(&mut slots.0.2, "live", map),
            3 => shed_record::fill(&mut slots.0.3, "kind", map),
            4 => shed_record::fill(&mut slots.0.4, "list", map),
            5 => shed_record::fill(&mut slots.0.5, "flag", map),
            6 => shed_record::fill(&mut slots.0.6, "four", map),
            7 | 14 => shed_record::fill(&mut slots.0.7, "type", map),
            8 => shed_record::fill(&mut slots.0.8, "a", map),
            9 => shed_record::fill(&mut slots.0.9, "b", map),
            10 => shed_record::fill(&mut slots.0.10, "c", map),
            11 => shed_record::fill(&mut slots.0.11, "d", map),
            12 => shed_record::fill(&mut slots.1.0, "e", map),
            13 => shed_record::fill(&mut slots.1.1, "f", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            note: shed_record::need(slots.0.1, "note")?,
            live: slots.0.2.unwrap_or_default(),
            kind: slots.0.3.unwrap_or_default(),
            list: slots.0.4.unwrap_or_default(),
            flag: shed_record::need(slots.0.5, "flag")?,
            four: slots.0.6.unwrap_or_else(four),
            r#type: shed_record::need(slots.0.7, "type")?,
            a: shed_record::need(slots.0.8, "a")?,
            b: shed_record::need(slots.0.9, "b")?,
            c: shed_record::need(slots.0.10, "c")?,
            d: shed_record::need(slots.0.11, "d")?,
            e: shed_record::need(slots.1.0, "e")?,
            f: shed_record::need(slots.1.1, "f")?,
        })
    }

    fn count(&self) -> usize {
        11
            + usize::from(self.kind.is_some())
            + usize::from(!Vec::is_empty(&self.list))
            + usize::from(!std::ops::Not::not(&self.flag))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("note", &self.note)?;
        to.serialize_field("live", &self.live)?;
        if self.kind.is_some() {
            to.serialize_field("kind", &self.kind)?;
        }
        if !Vec::is_empty(&self.list) {
            to.serialize_field("list", &self.list)?;
        }
        if !std::ops::Not::not(&self.flag) {
            to.serialize_field("flag", &self.flag)?;
        }
        to.serialize_field("four", &self.four)?;
        to.serialize_field("type", &self.r#type)?;
        to.serialize_field("a", &self.a)?;
        to.serialize_field("b", &self.b)?;
        to.serialize_field("c", &self.c)?;
        to.serialize_field("d", &self.d)?;
        to.serialize_field("e", &self.e)?;
        to.serialize_field("f", &self.f)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Plain: write, read);

impl shed_record::Record for Strict {
    const NAME: &'static str = "Strict";
    const KEYS: &'static [&'static str] = &["one", "two"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<i64>,
            ::core::option::Option<Option<Whole>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "one", map),
            1 => shed_record::fill(&mut slots.0.1, "two", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            one: shed_record::need(slots.0.0, "one")?,
            two: slots.0.1.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("one", &self.one)?;
        to.serialize_field("two", &self.two)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Strict: write, read);

impl shed_record::Record for Whole {
    const NAME: &'static str = "Whole";
    const KEYS: &'static [&'static str] = &["size", "words", "end"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<u32>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<f64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "size", map),
            1 => shed_record::fill(&mut slots.0.1, "words", map),
            2 => shed_record::fill(&mut slots.0.2, "end", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            size: slots.0.0.unwrap_or(whole.size),
            words: slots.0.1.unwrap_or(whole.words),
            end: slots.0.2.unwrap_or(whole.end),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.end.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("size", &self.size)?;
        to.serialize_field("words", &self.words)?;
        if self.end.is_some() {
            to.serialize_field("end", &self.end)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Whole: write, read);

impl shed_record::Unit for Mood {
    const NAME: &'static str = "Mood";
    const WIRE: &'static [&'static str] = &["at_rest", "up!"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::AtRest),
            1 => ::core::option::Option::Some(Self::Up),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::AtRest => (0, "at_rest"),
            Self::Up => (1, "up!"),
        }
    }
}
shed_record::codec!(Mood: write_unit, read_unit);

impl shed_record::Unit for Dashed {
    const NAME: &'static str = "Dashed";
    const WIRE: &'static [&'static str] = &["one-two", "three"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::OneTwo),
            1 => ::core::option::Option::Some(Self::Three),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::OneTwo => (0, "one-two"),
            Self::Three => (1, "three"),
        }
    }
}
shed_record::codec!(Dashed: write_unit, read_unit);

impl shed_record::Unit for Lower {
    const NAME: &'static str = "Lower";
    const WIRE: &'static [&'static str] = &["onetwo", "three"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::OneTwo),
            1 => ::core::option::Option::Some(Self::Three),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::OneTwo => (0, "onetwo"),
            Self::Three => (1, "three"),
        }
    }
}
shed_record::codec!(Lower: write_unit, read_unit);

impl shed_record::Unit for AsIs {
    const NAME: &'static str = "AsIs";
    const WIRE: &'static [&'static str] = &["OneTwo", "Three"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::OneTwo),
            1 => ::core::option::Option::Some(Self::Three),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::OneTwo => (0, "OneTwo"),
            Self::Three => (1, "Three"),
        }
    }
}
shed_record::codec!(AsIs: write_unit, read_unit);

impl shed_record::Record for Unnamed {
    const NAME: &'static str = "Unnamed";
    const KEYS: &'static [&'static str] = &["", "two"];
    const FIELDS: usize = 2;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<u8>,
            ::core::option::Option<u8>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "", map),
            1 => shed_record::fill(&mut slots.0.1, "two", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            one: shed_record::need(slots.0.0, "")?,
            two: slots.0.1.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("", &self.one)?;
        to.serialize_field("two", &self.two)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Unnamed: write, read);

impl shed_record::Record for Aliased {
    const NAME: &'static str = "Aliased";
    const KEYS: &'static [&'static str] = &["one", "", "old"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u8>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0..3 => shed_record::fill(&mut slots.0.0, "one", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            one: shed_record::need(slots.0.0, "one")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("one", &self.one)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Aliased: write, read);

impl shed_record::Record for Apart {
    const NAME: &'static str = "Apart";
    const KEYS: &'static [&'static str] = &["one", "two", "", "old", "second", "2"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u8>,
            ::core::option::Option<u8>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 | 2 | 3 => shed_record::fill(&mut slots.0.0, "one", map),
            1 | 4 | 5 => shed_record::fill(&mut slots.0.1, "two", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            one: shed_record::need(slots.0.0, "one")?,
            two: slots.0.1.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("one", &self.one)?;
        to.serialize_field("two", &self.two)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Apart: write, read);

impl shed_record::Unit for Blank {
    const NAME: &'static str = "Blank";
    const WIRE: &'static [&'static str] = &["", "Full"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Empty),
            1 => ::core::option::Option::Some(Self::Full),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Empty => (0, ""),
            Self::Full => (1, "Full"),
        }
    }
}
shed_record::codec!(Blank: write_unit, read_unit);

impl shed_record::Record for Literals {
    const NAME: &'static str = "Literals";
    const KEYS: &'static [&'static str] = &["tag", "lines"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<[u8; "tag".len()]>,
            ::core::option::Option<[u8; "a  b
        c" .len()]>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "tag", map),
            1 => shed_record::fill(&mut slots.0.1, "lines", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            tag: shed_record::need(slots.0.0, "tag")?,
            lines: shed_record::need(slots.0.1, "lines")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("tag", &self.tag)?;
        to.serialize_field("lines", &self.lines)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Literals: write, read);
