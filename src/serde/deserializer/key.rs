//! Reads a key of an object.

use crate::{
    error::Error,
    number::{Number, NumberBuf},
    serde::{depth::Depth, deserializer::number, json_text, plain_number::PlainInteger, recognition::Questions},
    write::quoted,
};
use alloc::string::ToString;
use serde_core::{
    Deserializer,
    de::{Error as _, Unexpected, Visitor, value::BorrowedStrDeserializer},
    forward_to_deserialize_any,
};

/// The deserializer for a key.
///
/// A key is a string. If a type asks for a number or a boolean and the key spells one, the type gets it. That way a map
/// with such keys can be read back from what [`to_value`](crate::to_value) makes of it.
pub(super) struct Key<'a> {
    /// The key without its quotes and escapes.
    text: &'a str,
    /// The depth of the member values.
    depth: Depth,
    /// How the crate's types recognize this deserializer.
    questions: Questions,
}

impl<'a> Key<'a> {
    /// Creates a deserializer for the key `text` of a member at `depth`.
    pub(super) fn new(text: &'a str, depth: Depth) -> Key<'a> {
        Key {
            text,
            depth,
            questions: Questions::default(),
        }
    }

    /// Returns the deserializer for the same key inside an option or a newtype struct.
    fn wrapped(&self) -> Result<Key<'a>, Error> {
        let depth = self.depth.wrapped().map_err(Error::custom)?;
        Ok(Key::new(self.text, depth))
    }

    /// Parses the key as a number and shows it to `visitor` with `show`. Fails if the key isn't a number.
    fn show_number<V: Visitor<'a>>(self, visitor: V, show: impl FnOnce(&Number, V) -> Result<V::Value, Error>) -> Result<V::Value, Error> {
        match self.text.parse::<NumberBuf>() {
            Ok(number) => show(&number, visitor),
            Err(_) => Err(self.refused(&visitor)),
        }
    }

    /// Parses the key as an integer and shows it to `visitor`.
    ///
    /// The key has to be written as plain digits, with a minus sign if it's negative. Otherwise the keys `1` and `1.0`
    /// of an object would end up as the same key of a map.
    fn show_integer<V: Visitor<'a>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.text.parse::<NumberBuf>().ok().as_deref().and_then(PlainInteger::of) {
            Some(integer) => number::show_plain_integer(integer, visitor),
            None => Err(self.refused(&visitor)),
        }
    }

    /// Returns the error for a key that isn't what `visitor` wants.
    fn refused(&self, visitor: &impl Visitor<'a>) -> Error {
        Error::invalid_type(Unexpected::Str(self.text), visitor)
    }
}

/// The methods for the integer types.
macro_rules! deserialize_integers {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            self.show_integer(visitor)
        }
    )*};
}

impl<'de> Deserializer<'de> for Key<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_borrowed_str(self.text)
    }

    deserialize_integers! {
        deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64 deserialize_i128
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64 deserialize_u128
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.show_number(visitor, number::show_as_f32)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.show_number(visitor, number::show_as_f64)
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.text {
            "true" => visitor.visit_bool(true),
            "false" => visitor.visit_bool(false),
            _ => Err(self.refused(&visitor)),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self.wrapped()?)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Error> {
        match name {
            json_text::NAME => visitor.visit_borrowed_str(self.text),
            // The document can spell the key with escapes, and this is the key without them. So there's no JSON text of
            // it to lend, and it gets written anew.
            json_text::RAW_NAME => visitor.visit_byte_buf(quoted(self.text).to_string().into_bytes()),
            json_text::NUMBER_NAME => self.show_number(visitor, |number, visitor| visitor.visit_bytes(number.as_str().as_bytes())),
            _ => visitor.visit_newtype_struct(self.wrapped()?),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(self, _name: &'static str, _variants: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        visitor.visit_enum(BorrowedStrDeserializer::new(self.text))
    }

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }

    fn is_human_readable(&self) -> bool {
        self.questions.answer()
    }
}
