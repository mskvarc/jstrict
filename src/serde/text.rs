//! Writes any type straight to its text.
//!
//! [`TextSerializer`] writes one thing into a [`Room`]. Either that's the caller's own vector, which `appending` hands
//! back, or it's a vector whose text goes to a file or a socket in pieces, which is what `stream` does. If the thing
//! has several parts, `parts` writes them one after the other. `fields` uses that for a struct and `members` for a map,
//! whose keys are written by `key`.
//!
//! For a small type, most of the work is in these calls. So a serializer fits into two registers, and rare cases have
//! functions of their own.
//!
//! The text is the same as for the value that [`to_value`](crate::to_value) builds from the type, and so is every
//! error, because callers shouldn't have to know which of the two they are using. A property test compares them. Only a
//! [`RawValue`](crate::RawValue) keeps something that a value doesn't, namely its whitespace and escapes.
//!
//! By the time something turns out not to be writable, some of its text has been written. The code that asked for it
//! removes that text again, with the help of `unfinished`. So a type can ignore the error of a part, or catch its
//! panic, and carry on, and the text is valid JSON without that part.

mod appending;
mod fields;
mod key;
mod members;
mod parts;
mod room;
#[cfg(feature = "std")]
mod stream;
mod unfinished;

#[cfg(feature = "std")]
pub(super) use crate::serde::text::stream::stream;

use crate::{
    error::Error,
    number::float_text,
    raw_value::RawValue,
    serde::{
        depth::Depth,
        error::NOT_DISPLAYED,
        json_text::{self, Struct},
        recognition::OwnQuestions,
        serializer::Serializer,
        text::{appending::Appending, fields::Fields, members::Members, parts::Parts, room::Room},
    },
    value::Value,
};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::fmt::{self, Write as _};
use itoa::{Buffer as IntegerBuffer, Integer};
use serde_core::{Serialize, Serializer as SerdeSerializer, ser::Error as _};
use zmij::{Buffer as FloatBuffer, Float};

/// Appends the text of `value` to `out`. If that fails, `out` has the same text as before.
pub(super) fn append<T: ?Sized + Serialize>(out: &mut Vec<u8>, value: &T) -> Result<(), Error> {
    let mut appending = Appending::to(out);
    value.serialize(TextSerializer::at(&mut appending.room, Depth::of_a_type()))?;
    appending.keep();
    Ok(())
}

/// Returns the text of `value`.
pub(super) fn string<T: ?Sized + Serialize>(value: &T) -> Result<String, Error> {
    let mut room = Room::behind(Vec::new());
    value.serialize(TextSerializer::at(&mut room, Depth::of_a_type()))?;
    room.into_string().ok_or_else(|| Error::custom("a part of the text is missing"))
}

/// The serializer that writes text.
struct TextSerializer<'r, 'o> {
    /// Where the text goes.
    room: &'r mut Room<'o>,
    /// How deep in the whole value this one is.
    depth: Depth,
    /// What to do with a string.
    strings: Strings,
    /// How the crate's types recognize this serializer.
    questions: OwnQuestions,
}

/// What a string that a type writes stands for.
#[derive(Clone, Copy, Debug)]
enum Strings {
    /// Itself, so it gets quotation marks and escapes.
    Quoted,
    /// JSON text from one of the crate's own types, which is copied as it is.
    Copied,
}

impl<'r, 'o> TextSerializer<'r, 'o> {
    /// Creates a serializer for a part at `depth`.
    #[inline]
    fn at(room: &'r mut Room<'o>, depth: Depth) -> TextSerializer<'r, 'o> {
        TextSerializer {
            room,
            depth,
            strings: Strings::Quoted,
            questions: OwnQuestions::default(),
        }
    }

    /// Returns the depth of the items or members of an array or object at this depth.
    #[inline]
    fn inside(&self) -> Result<Depth, Error> {
        self.depth.deeper().map_err(Error::custom)
    }

    /// Returns the depth of what is inside an option or a newtype struct at this depth.
    #[inline]
    fn wrapped(&self) -> Result<Depth, Error> {
        self.depth.wrapped().map_err(Error::custom)
    }

    /// Writes an integer.
    #[inline]
    fn integer(self, integer: impl Integer) {
        self.room.text(IntegerBuffer::new().format(integer));
    }

    /// Writes a float.
    #[inline]
    fn float<F: Float + Into<f64>>(self, float: F) -> Result<(), Error> {
        match float_text::text_without_exponent(float, &mut FloatBuffer::new()) {
            Some(text) => {
                self.room.text(text);
                Ok(())
            }
            None => self.any_float(float),
        }
    }

    /// Writes a float whose text may have an exponent. Fails for NaN and the infinities, which have no text.
    #[cold]
    #[inline(never)]
    fn any_float<F: Float + Into<f64>>(self, float: F) -> Result<(), Error> {
        self.room.text(&float_text::text(float, &mut FloatBuffer::new())?);
        Ok(())
    }

    /// Writes a string.
    #[inline]
    fn string(self, text: &str) {
        match self.strings {
            Strings::Quoted => self.room.string(text),
            Strings::Copied => self.room.text(text),
        }
    }
}

/// Writes a value whose text came from another crate or through a wrapper. Such a text can have whitespace in it or not
/// be JSON, so it was parsed first.
fn write_value(room: &mut Room<'_>, value: &Value) -> Result<(), Error> {
    match value {
        Value::Number(number) => room.text(number.as_str()),
        Value::String(string) => room.string(string),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => Pieces::write(room, Strings::Copied, value)?,
    }
    Ok(())
}

/// Receives the text of a type with `Display`, piece by piece.
struct Pieces<'r, 'o> {
    /// Where the text goes.
    room: &'r mut Room<'o>,
    /// Whether the pieces belong to a string or are JSON to copy.
    strings: Strings,
}

impl Pieces<'_, '_> {
    /// Writes the text that `value` displays.
    fn write<T: ?Sized + fmt::Display>(room: &mut Room<'_>, strings: Strings, value: &T) -> Result<(), Error> {
        write!(Pieces { room, strings }, "{value}").map_err(|_| Error::custom(NOT_DISPLAYED))
    }
}

impl fmt::Write for Pieces<'_, '_> {
    fn write_str(&mut self, piece: &str) -> fmt::Result {
        match self.strings {
            Strings::Quoted => self.room.part_of_a_string(piece),
            Strings::Copied => self.room.text(piece),
        }
        self.room.hand_over_if_full().map_err(|_| fmt::Error)
    }
}

/// The methods for the integer types.
macro_rules! serialize_integers {
    ($($method:ident $integer:ty;)*) => {$(
        #[inline]
        fn $method(self, integer: $integer) -> Result<(), Error> {
            self.integer(integer);
            Ok(())
        }
    )*};
}

impl<'r, 'o> SerdeSerializer for TextSerializer<'r, 'o> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Parts<'r, 'o>;
    type SerializeTuple = Parts<'r, 'o>;
    type SerializeTupleStruct = Parts<'r, 'o>;
    type SerializeTupleVariant = Parts<'r, 'o>;
    type SerializeMap = Members<'r, 'o>;
    type SerializeStruct = Fields<'r, 'o>;
    type SerializeStructVariant = Parts<'r, 'o>;

    serialize_integers! {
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
    }

    #[inline]
    fn serialize_bool(self, value: bool) -> Result<(), Error> {
        self.room.text(if value { "true" } else { "false" });
        Ok(())
    }

    #[inline]
    fn serialize_f32(self, value: f32) -> Result<(), Error> {
        self.float(value)
    }

    #[inline]
    fn serialize_f64(self, value: f64) -> Result<(), Error> {
        self.float(value)
    }

    #[inline]
    fn serialize_char(self, value: char) -> Result<(), Error> {
        self.string(value.encode_utf8(&mut [0; 4]));
        Ok(())
    }

    #[inline]
    fn serialize_str(self, value: &str) -> Result<(), Error> {
        self.string(value);
        Ok(())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), Error> {
        let mut array = Parts::array(self.inside()?, self.room);
        value.iter().try_for_each(|byte| array.item(byte))?;
        array.finish();
        Ok(())
    }

    #[inline]
    fn serialize_none(self) -> Result<(), Error> {
        self.serialize_unit()
    }

    #[inline]
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Error> {
        let depth = self.wrapped()?;
        value.serialize(TextSerializer { depth, ..self })
    }

    #[inline]
    fn serialize_unit(self) -> Result<(), Error> {
        self.room.text("null");
        Ok(())
    }

    #[inline]
    fn serialize_unit_struct(self, name: &'static str) -> Result<(), Error> {
        Struct::named(name)?;
        self.serialize_unit()
    }

    #[inline]
    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<(), Error> {
        self.serialize_str(variant)
    }

    #[inline]
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, name: &'static str, value: &T) -> Result<(), Error> {
        let depth = self.wrapped()?;
        match Struct::named(name)? {
            Struct::Fields => value.serialize(TextSerializer { depth, ..self }),
            Struct::OwnText if json_text::is_own_text::<T>() => {
                let start = self.room.end();
                let strings = Strings::Copied;
                value.serialize(TextSerializer {
                    strings,
                    ..TextSerializer::at(self.room, depth)
                })?;
                debug_assert!(
                    self.room.text_from(start).is_none_or(|text| RawValue::parse_bytes(text).is_ok()),
                    "a type of jstrict writes JSON"
                );
                Ok(())
            }
            Struct::OwnText | Struct::OtherText => write_value(self.room, &json_text::read(value.serialize(Serializer::at(depth))?)?),
        }
    }

    #[inline]
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _name: &'static str, _index: u32, variant: &'static str, value: &T) -> Result<(), Error> {
        let mut object = Parts::object(self.inside()?, self.room);
        object.member(variant, value)?;
        object.finish();
        Ok(())
    }

    #[inline]
    fn serialize_seq(self, _len: Option<usize>) -> Result<Parts<'r, 'o>, Error> {
        Ok(Parts::array(self.inside()?, self.room))
    }

    #[inline]
    fn serialize_tuple(self, _len: usize) -> Result<Parts<'r, 'o>, Error> {
        self.serialize_seq(None)
    }

    #[inline]
    fn serialize_tuple_struct(self, name: &'static str, _len: usize) -> Result<Parts<'r, 'o>, Error> {
        Struct::named(name)?;
        self.serialize_seq(None)
    }

    #[inline]
    fn serialize_tuple_variant(self, _name: &'static str, _index: u32, variant: &'static str, _len: usize) -> Result<Parts<'r, 'o>, Error> {
        let depth = self.inside()?.deeper().map_err(Error::custom)?;
        Ok(Parts::array_of_variant(variant, depth, self.room))
    }

    #[inline]
    fn serialize_map(self, _len: Option<usize>) -> Result<Members<'r, 'o>, Error> {
        Ok(Members::of(Parts::object(self.inside()?, self.room)))
    }

    #[inline]
    fn serialize_struct(self, name: &'static str, len: usize) -> Result<Fields<'r, 'o>, Error> {
        match Struct::named(name)? {
            Struct::Fields => Ok(Fields::Object(Parts::object(self.inside()?, self.room))),
            // Every type of this crate is a newtype struct here, so the text in a struct with fields comes from another
            // crate.
            Struct::OwnText | Struct::OtherText => Ok(Fields::JsonText {
                built: Box::new(Serializer::at(self.depth).serialize_struct(name, len)?),
                room: self.room,
            }),
        }
    }

    #[inline]
    fn serialize_struct_variant(self, _name: &'static str, _index: u32, variant: &'static str, _len: usize) -> Result<Parts<'r, 'o>, Error> {
        let depth = self.inside()?.deeper().map_err(Error::custom)?;
        Ok(Parts::object_of_variant(variant, depth, self.room))
    }

    /// Writes what `value` displays piece by piece, so it doesn't need a `String`.
    fn collect_str<T: ?Sized + fmt::Display>(self, value: &T) -> Result<(), Error> {
        match self.strings {
            Strings::Quoted => {
                self.room.ascii(*b"\"");
                Pieces::write(self.room, Strings::Quoted, value)?;
                self.room.ascii(*b"\"");
                Ok(())
            }
            Strings::Copied => Pieces::write(self.room, Strings::Copied, value),
        }
    }

    #[inline]
    fn is_human_readable(&self) -> bool {
        self.questions.answer()
    }
}
