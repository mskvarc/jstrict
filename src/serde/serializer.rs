//! Turns any type into a value.
//!
//! [`Serializer`] makes a value out of one thing. If that has several parts, `array` and `object` collect them, and
//! each part gets a serializer of its own.

mod array;
mod object;

pub(super) use crate::serde::serializer::object::key_of;
pub use crate::serde::serializer::{array::SerializeArray, object::SerializeObject};

use crate::{
    error::Error,
    serde::{
        depth::Depth,
        error::NOT_DISPLAYED,
        json_text::{self, Struct},
        recognition::Questions,
    },
    value::{Array, Object, Value},
};
use alloc::string::String;
use core::fmt::{self, Write as _};
use serde_core::{Serialize, Serializer as SerdeSerializer, ser::Error as _};

/// Builds a [`Value`] from anything that serde can serialize.
///
/// You need it when some code asks for a serde serializer, for example a wrapper from another crate. For everything
/// else, [`to_value`](crate::to_value) is shorter.
///
/// ```
/// use jstrict::{Serializer, json};
/// use serde::Serializer as _;
///
/// let list = Serializer::new().collect_seq([1, 2, 3])?;
/// assert_eq!(list, json!([1, 2, 3]));
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Serializers with the same error
///
/// A [`Number`](crate::Number) hands its text to every serializer whose error type is [`Error`], unless it's written as
/// a plain integer that fits `i64` or `u64`. The text arrives as a newtype struct with a private name and a string in
/// it. That's how it gets through a wrapper around this serializer and through serde's own buffers.
///
/// So if you write a wrapper, pass newtype structs on together with their names. If you write a serializer that
/// produces something other than a [`Value`], give it an error type of its own.
#[derive(Debug)]
pub struct Serializer {
    /// How deep in the whole value this one is.
    depth: Depth,
    /// How the crate's types recognize this serializer.
    questions: Questions,
}

impl Serializer {
    /// Creates a serializer for one value.
    ///
    /// ```
    /// use jstrict::{Serializer, json};
    /// use serde::Serialize;
    ///
    /// assert_eq!("text".serialize(Serializer::new())?, json!("text"));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn new() -> Serializer {
        Serializer::at(Depth::of_a_type())
    }

    /// Creates a serializer for a part at `depth`.
    pub(super) fn at(depth: Depth) -> Serializer {
        Serializer {
            depth,
            questions: Questions::default(),
        }
    }

    /// Returns the depth of the items or members of an array or object at this depth.
    fn inside(&self) -> Result<Depth, Error> {
        self.depth.deeper().map_err(Error::custom)
    }

    /// Returns the serializer for what is inside an option or a newtype struct at this depth.
    fn wrapped(&self) -> Result<Serializer, Error> {
        self.depth.wrapped().map(Serializer::at).map_err(Error::custom)
    }
}

impl Default for Serializer {
    fn default() -> Serializer {
        Serializer::new()
    }
}

/// The serializer methods for types that convert into a value with `From`.
macro_rules! serialize_scalars {
    ($($method:ident $scalar:ty;)*) => {$(
        fn $method(self, value: $scalar) -> Result<Value, Error> {
            Ok(Value::from(value))
        }
    )*};
}

impl SerdeSerializer for Serializer {
    type Ok = Value;
    type Error = Error;
    type SerializeSeq = SerializeArray;
    type SerializeTuple = SerializeArray;
    type SerializeTupleStruct = SerializeArray;
    type SerializeTupleVariant = SerializeArray;
    type SerializeMap = SerializeObject;
    type SerializeStruct = SerializeObject;
    type SerializeStructVariant = SerializeObject;

    serialize_scalars! {
        serialize_bool bool;
        serialize_i8 i8;
        serialize_i16 i16;
        serialize_i32 i32;
        serialize_i64 i64;
        serialize_i128 i128;
        serialize_u8 u8;
        serialize_u16 u16;
        serialize_u32 u32;
        serialize_u64 u64;
        serialize_u128 u128;
        serialize_char char;
        serialize_str &str;
    }

    fn serialize_f32(self, value: f32) -> Result<Value, Error> {
        Ok(Value::try_from(value)?)
    }

    fn serialize_f64(self, value: f64) -> Result<Value, Error> {
        Ok(Value::try_from(value)?)
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<Value, Error> {
        self.inside()?;
        Ok(value.iter().copied().collect::<Array>().into())
    }

    fn serialize_none(self) -> Result<Value, Error> {
        Ok(Value::Null)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Value, Error> {
        value.serialize(self.wrapped()?)
    }

    fn serialize_unit(self) -> Result<Value, Error> {
        Ok(Value::Null)
    }

    fn serialize_unit_struct(self, name: &'static str) -> Result<Value, Error> {
        Struct::named(name)?;
        Ok(Value::Null)
    }

    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<Value, Error> {
        Ok(Value::from(variant))
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, name: &'static str, value: &T) -> Result<Value, Error> {
        match Struct::named(name)? {
            Struct::Fields => value.serialize(self.wrapped()?),
            Struct::OwnText | Struct::OtherText => json_text::read(value.serialize(self.wrapped()?)?),
        }
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _name: &'static str, _index: u32, variant: &'static str, value: &T) -> Result<Value, Error> {
        let value = value.serialize(Serializer::at(self.inside()?))?;
        Becomes::Variant(variant).finish(value)
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<SerializeArray, Error> {
        Ok(SerializeArray::new(Becomes::Itself, self.inside()?, len))
    }

    fn serialize_tuple(self, len: usize) -> Result<SerializeArray, Error> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(self, name: &'static str, len: usize) -> Result<SerializeArray, Error> {
        Struct::named(name)?;
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(self, _name: &'static str, _index: u32, variant: &'static str, len: usize) -> Result<SerializeArray, Error> {
        let depth = self.inside()?.deeper().map_err(Error::custom)?;
        Ok(SerializeArray::new(Becomes::Variant(variant), depth, Some(len)))
    }

    fn serialize_map(self, len: Option<usize>) -> Result<SerializeObject, Error> {
        Ok(SerializeObject::new(Becomes::Itself, self.inside()?, len))
    }

    fn serialize_struct(self, name: &'static str, len: usize) -> Result<SerializeObject, Error> {
        match Struct::named(name)? {
            Struct::Fields => self.serialize_map(Some(len)),
            // The struct doesn't count as a level, because the value takes its place.
            Struct::OwnText | Struct::OtherText => Ok(SerializeObject::new(Becomes::JsonText, self.depth, Some(len))),
        }
    }

    fn serialize_struct_variant(self, _name: &'static str, _index: u32, variant: &'static str, len: usize) -> Result<SerializeObject, Error> {
        let depth = self.inside()?.deeper().map_err(Error::custom)?;
        Ok(SerializeObject::new(Becomes::Variant(variant), depth, Some(len)))
    }

    /// Keeps the `String` with the displayed text instead of copying it as serde would, and returns an error where
    /// serde would panic.
    fn collect_str<T: ?Sized + fmt::Display>(self, value: &T) -> Result<Value, Error> {
        let mut text = String::new();
        write!(text, "{value}").map_err(|_| Error::custom(NOT_DISPLAYED))?;
        Ok(Value::from(text))
    }

    fn is_human_readable(&self) -> bool {
        self.questions.answer()
    }
}

/// What an array or an object turns into once all of its parts are there.
#[derive(Clone, Copy, Debug)]
enum Becomes {
    /// The array or object itself.
    Itself,
    /// The only member of an object. The key is this name of an enum variant.
    Variant(&'static str),
    /// The value whose JSON text is in its only field.
    JsonText,
}

impl Becomes {
    /// Returns the value that `parts` turns into.
    fn finish(self, parts: Value) -> Result<Value, Error> {
        match self {
            Becomes::Itself => Ok(parts),
            Becomes::Variant(name) => Ok(Object::from([(name, parts)]).into()),
            Becomes::JsonText => {
                let mut fields = Object::try_from(parts).map_err(Error::custom)?.into_iter();
                match (fields.next(), fields.next()) {
                    (Some((_, text)), None) => json_text::read(text),
                    _ => Err(Error::custom("a raw JSON value has one field")),
                }
            }
        }
    }
}
