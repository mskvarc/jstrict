//! Gets the text of a number through one of serde's buffers.
//!
//! `#[serde(flatten)]`, untagged enums and a few others read a value into a buffer before they know what it's for. That
//! buffer can hold an `f64` and 64-bit integers, but not the text of a number. If neither of them is the exact number,
//! a mark goes into the buffer instead, and the crate's types recognize the number by it. The mark is a map with the
//! keys null, `false` and `0`, and the text is the value of all three.
//!
//! No data looks like that, because the keys of JSON are strings. A string can't be made out of a map either, so the
//! number is never mistaken for its text. And the keys of a Rust map all have one type. An `Option` accepts null and
//! keys of one other kind, but only a type that accepts any kind of key gets past both a boolean and an integer.
//!
//! The map is wrapped in newtype structs, so that the error of an `f64` can say what it found. Each newtype struct in
//! the type that is being read unwraps one of them.

use crate::{error::Error, number::Number, value::Str};
use core::any;
use serde_core::{
    Deserializer,
    de::{
        DeserializeSeed,
        IgnoredAny,
        MapAccess,
        Visitor,
        value::{BoolDeserializer, StrDeserializer, U8Deserializer, UnitDeserializer},
    },
    forward_to_deserialize_any,
};

/// The number of newtype structs around the map. With up to three newtype structs of its own around a float, a type
/// gets an error that talks about a number. With more than that, the error talks about an object.
const WRAPPERS: u8 = 4;

/// The start of the type name of serde's buffer. Some compilers write its lifetime after that.
const BUFFER: &str = "serde_core::private::content::Content";

/// Whether a visitor that makes a `T` fills one of serde's buffers.
///
/// Only a buffer should get the map. A type from another crate that accepts anything, such as a CBOR value, would keep
/// the map as data where it should get an error. serde doesn't say who is asking, so this checks the type name, which
/// is private to serde. If that name ever changes, a number that a buffer can't hold becomes an error, and a test
/// fails. That's why no release promises that such a number gets through.
pub(super) fn is_buffer<T>() -> bool {
    any::type_name::<T>().starts_with(BUFFER)
}

/// Shows the text of `number` to the visitor of a buffer.
pub(super) fn show_text<'de, V: Visitor<'de>>(number: &Number, visitor: V) -> Result<V::Value, Error> {
    let wrappers = WRAPPERS;
    Wrapped { number, wrappers }.deserialize_any(visitor)
}

/// Reads the text of a number out of a buffer. `members` belongs to a map whose first key was null and has already been
/// read. Returns `None` if [`show_text`] didn't make this map.
pub(super) fn read_text<'de, A: MapAccess<'de>>(members: &mut A) -> Result<Option<Str>, A::Error> {
    let text = members.next_value()?;
    let has_all = members.next_entry::<bool, IgnoredAny>()?.is_some() && members.next_entry::<u8, IgnoredAny>()?.is_some();
    Ok(has_all.then_some(text))
}

/// The mark for a number, inside its newtype structs.
struct Wrapped<'n> {
    /// The number.
    number: &'n Number,
    /// How many newtype structs are still around the map.
    wrappers: u8,
}

impl<'de> Deserializer<'de> for Wrapped<'_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.wrappers.checked_sub(1) {
            Some(wrappers) => visitor.visit_newtype_struct(Wrapped { wrappers, ..self }),
            None => visitor.visit_map(Mark {
                number: self.number,
                next: Some(MarkKey::Null),
            }),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

/// The members of the map that represents a number.
struct Mark<'n> {
    /// The number, whose text is the value of each member.
    number: &'n Number,
    /// The key that comes next.
    next: Option<MarkKey>,
}

/// A key of the map.
#[derive(Clone, Copy)]
enum MarkKey {
    /// Null. It comes first because an `Option` can read it.
    Null,
    /// A boolean.
    False,
    /// An integer.
    Zero,
}

impl<'de> MapAccess<'de> for Mark<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        let Some(key) = self.next else { return Ok(None) };
        let (read, next) = match key {
            MarkKey::Null => (seed.deserialize(UnitDeserializer::new()), Some(MarkKey::False)),
            MarkKey::False => (seed.deserialize(BoolDeserializer::new(false)), Some(MarkKey::Zero)),
            MarkKey::Zero => (seed.deserialize(U8Deserializer::new(0)), None),
        };
        self.next = next;
        read.map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        seed.deserialize(StrDeserializer::new(self.number.as_str()))
    }
}
