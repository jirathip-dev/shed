#![forbid(unsafe_code)]

use std::fmt;
use std::marker::PhantomData;

use serde::de::{
    self, Deserialize, DeserializeSeed, Deserializer, EnumAccess, Error as _, IgnoredAny,
    MapAccess, SeqAccess, VariantAccess as _, Visitor,
};
use serde::ser::{SerializeStruct, Serializer};

/// A struct with named fields, as a table.
pub trait Record: Sized {
    const NAME: &'static str;
    const KEYS: &'static [&'static str];
    const FIELDS: usize;
    const DENY: bool;
    type Slots: Default;

    fn take<'de, A: MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> Result<(), A::Error>;
    fn build<E: de::Error>(slots: Self::Slots) -> Result<Self, E>;
    fn count(&self) -> usize;
    fn put<S: SerializeStruct>(&self, to: &mut S) -> Result<(), S::Error>;
}

/// An enum with unit variants only, as a table.
pub trait Unit: Sized + 'static {
    const NAME: &'static str;
    const WIRE: &'static [&'static str];

    fn nth(at: usize) -> Option<Self>;
    fn wire(&self) -> (u32, &'static str);
}

#[macro_export]
macro_rules! tables {
    ($module:literal) => {
        include!(concat!("../generated/tables/", $module, ".rs"));
    };
}

#[macro_export]
macro_rules! codec {
    ($type:ident: $write:ident, $read:ident) => {
        impl serde::Serialize for $type {
            fn serialize<S: serde::Serializer>(
                &self,
                to: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                $crate::$write(self, to)
            }
        }

        impl<'de> serde::Deserialize<'de> for $type {
            fn deserialize<D: serde::Deserializer<'de>>(
                from: D,
            ) -> ::core::result::Result<Self, D::Error> {
                $crate::$read(from)
            }
        }
    };
}

/// Write a record.
pub fn write<T: Record, S: Serializer>(record: &T, to: S) -> Result<S::Ok, S::Error> {
    let mut out = to.serialize_struct(T::NAME, record.count())?;
    record.put(&mut out)?;
    out.end()
}

/// Read a record.
pub fn read<'de, T: Record, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
    from.deserialize_struct(T::NAME, T::KEYS, Fields(PhantomData))
}

/// Write a unit variant.
pub fn write_unit<T: Unit, S: Serializer>(unit: &T, to: S) -> Result<S::Ok, S::Error> {
    let (at, wire) = unit.wire();
    to.serialize_unit_variant(T::NAME, at, wire)
}

/// Read a unit variant.
pub fn read_unit<'de, T: Unit, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
    from.deserialize_enum(T::NAME, T::WIRE, Variants(PhantomData))
}

/// Read a field's value into its slot; a second value for it is refused.
pub fn fill<'de, T: Deserialize<'de>, A: MapAccess<'de>>(
    slot: &mut Option<T>,
    key: &'static str,
    map: &mut A,
) -> Result<(), A::Error> {
    if slot.is_some() {
        return Err(A::Error::duplicate_field(key));
    }
    *slot = Some(map.next_value()?);
    Ok(())
}

/// The value of a field with no default: an `Option` left out is `None`, any other is refused.
pub fn need<'de, T: Deserialize<'de>, E: de::Error>(
    slot: Option<T>,
    key: &'static str,
) -> Result<T, E> {
    slot.map_or_else(|| T::deserialize(Missing(key, PhantomData)), Ok)
}

struct Missing<E>(&'static str, PhantomData<E>);

impl<'de, E: de::Error> Deserializer<'de> for Missing<E> {
    type Error = E;

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, E> {
        Err(E::missing_field(self.0))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_none()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

struct Fields<T>(PhantomData<T>);

impl<'de, T: Record> Visitor<'de> for Fields<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "struct {}", T::NAME)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<T, A::Error> {
        let mut slots = T::Slots::default();
        while let Some(found) = map.next_key_seed(Key(T::KEYS))? {
            match found {
                Ok(at) => T::take(&mut slots, at, &mut map)?,
                Err(key) if T::DENY => return Err(A::Error::unknown_field(&key, T::KEYS)),
                Err(_) => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        T::build(slots)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<T, A::Error> {
        let mut slots = T::Slots::default();
        let mut items = Items { seq, ended: false };
        for at in 0..T::FIELDS {
            match T::take(&mut slots, at, &mut items) {
                Err(_) if items.ended => break,
                taken => taken?,
            }
        }
        T::build(slots)
    }
}

struct Items<A> {
    seq: A,
    ended: bool,
}

impl<'de, A: SeqAccess<'de>> MapAccess<'de> for Items<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        _: K,
    ) -> Result<Option<K::Value>, A::Error> {
        Ok(None)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        let item = self.seq.next_element_seed(seed)?;
        self.ended = item.is_none();
        item.ok_or_else(|| A::Error::custom("the array ended"))
    }
}

struct Key(&'static [&'static str]);

impl<'de> DeserializeSeed<'de> for Key {
    type Value = Result<usize, String>;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<Self::Value, D::Error> {
        from.deserialize_identifier(self)
    }
}

impl Visitor<'_> for Key {
    type Value = Result<usize, String>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("field identifier")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<Self::Value, E> {
        Ok((self.0.iter().position(|k| *k == key)).ok_or_else(|| key.to_owned()))
    }
}

struct Variants<T>(PhantomData<T>);

impl<'de, T: Unit> Visitor<'de> for Variants<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "enum {}", T::NAME)
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<T, A::Error> {
        let (unit, rest) = data.variant_seed(self)?;
        rest.unit_variant()?;
        Ok(unit)
    }

    fn visit_str<E: de::Error>(self, wire: &str) -> Result<T, E> {
        let at = T::WIRE.iter().position(|w| *w == wire);
        (at.and_then(T::nth)).ok_or_else(|| E::unknown_variant(wire, T::WIRE))
    }
}

impl<'de, T: Unit> DeserializeSeed<'de> for Variants<T> {
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<T, D::Error> {
        from.deserialize_identifier(self)
    }
}
