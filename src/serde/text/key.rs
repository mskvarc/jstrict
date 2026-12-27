//! Writes a key of a map, which can be of any type.

use crate::{
    error::Error,
    serde::{
        depth::Depth,
        json_text::{self, Struct},
        recognition::OwnQuestions,
        serializer::{SerializeArray, SerializeObject, Serializer, key_of},
        text::{
            Pieces,
            Strings,
            room::{Comma, Room},
        },
    },
    value::Value,
};
use core::fmt;
use itoa::{Buffer, Integer};
use serde_core::{
    Serialize,
    Serializer as SerdeSerializer,
    ser::{self, Error as _},
};

/// The serializer that writes a key and the colon after it.
///
/// Most keys are strings, and some are integers. For everything else the serializer for values builds the key first,
/// and [`key_of`] decides whether it can be one.
pub(super) struct KeySerializer<'r, 'o> {
    /// Where the text goes.
    room: &'r mut Room<'o>,
    /// The depth of the key.
    depth: Depth,
    /// The comma before the key.
    comma: Comma,
    /// How the crate's types recognize this serializer.
    questions: OwnQuestions,
}

impl<'r, 'o> KeySerializer<'r, 'o> {
    /// Creates a serializer for a key at `depth`.
    #[inline]
    pub(super) fn at(room: &'r mut Room<'o>, depth: Depth, comma: Comma) -> KeySerializer<'r, 'o> {
        KeySerializer {
            room,
            depth,
            comma,
            questions: OwnQuestions::default(),
        }
    }

    /// Writes a string.
    #[inline]
    fn string(self, text: &str) {
        self.room.key(self.comma, text);
    }

    /// Writes an integer as a string.
    #[inline]
    fn integer(self, integer: impl Integer) {
        self.string(Buffer::new().format(integer));
    }

    /// Writes any other key. Fails if `value` can't be one.
    fn value(self, value: Value) -> Result<(), Error> {
        self.string(&key_of(value)?);
        Ok(())
    }

    /// Returns a serializer that builds the key as a value.
    fn builder(&self) -> Serializer {
        Serializer::at(self.depth)
    }

    /// Returns a key that has parts, which `built` collects one by one.
    fn of<B>(self, built: B) -> Built<Self, B> {
        Built { key: self, built }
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

/// The methods for keys that are built as a value first.
macro_rules! build {
    ($($method:ident($($argument:ident: $type:ty),*);)*) => {$(
        fn $method(self, $($argument: $type),*) -> Result<(), Error> {
            let value = self.builder().$method($($argument),*)?;
            self.value(value)
        }
    )*};
}

/// The methods for keys that are built part by part.
macro_rules! build_parts {
    ($($method:ident($($argument:ident: $type:ty),*) -> $built:ident;)*) => {$(
        fn $method(self, $($argument: $type),*) -> Result<Built<Self, $built>, Error> {
            let built = self.builder().$method($($argument),*)?;
            Ok(self.of(built))
        }
    )*};
}

impl SerdeSerializer for KeySerializer<'_, '_> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Built<Self, SerializeArray>;
    type SerializeTuple = Built<Self, SerializeArray>;
    type SerializeTupleStruct = Built<Self, SerializeArray>;
    type SerializeTupleVariant = Built<Self, SerializeArray>;
    type SerializeMap = Built<Self, SerializeObject>;
    type SerializeStruct = Built<Self, SerializeObject>;
    type SerializeStructVariant = Built<Self, SerializeObject>;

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

    build! {
        serialize_bool(value: bool);
        serialize_f32(value: f32);
        serialize_f64(value: f64);
        serialize_bytes(value: &[u8]);
        serialize_none();
        serialize_unit();
        serialize_unit_struct(name: &'static str);
    }

    build_parts! {
        serialize_seq(len: Option<usize>) -> SerializeArray;
        serialize_tuple(len: usize) -> SerializeArray;
        serialize_tuple_struct(name: &'static str, len: usize) -> SerializeArray;
        serialize_tuple_variant(name: &'static str, index: u32, variant: &'static str, len: usize) -> SerializeArray;
        serialize_map(len: Option<usize>) -> SerializeObject;
        serialize_struct(name: &'static str, len: usize) -> SerializeObject;
        serialize_struct_variant(name: &'static str, index: u32, variant: &'static str, len: usize) -> SerializeObject;
    }

    #[inline]
    fn serialize_char(self, value: char) -> Result<(), Error> {
        self.serialize_str(value.encode_utf8(&mut [0; 4]))
    }

    #[inline]
    fn serialize_str(self, value: &str) -> Result<(), Error> {
        self.string(value);
        Ok(())
    }

    #[inline]
    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<(), Error> {
        self.serialize_str(variant)
    }

    #[inline]
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Error> {
        let depth = self.depth.wrapped().map_err(Error::custom)?;
        value.serialize(KeySerializer { depth, ..self })
    }

    #[inline]
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, name: &'static str, value: &T) -> Result<(), Error> {
        let depth = self.depth.wrapped().map_err(Error::custom)?;
        match Struct::named(name)? {
            Struct::Fields => value.serialize(KeySerializer { depth, ..self }),
            Struct::OwnText | Struct::OtherText => {
                let value = json_text::read(value.serialize(Serializer::at(depth))?)?;
                self.value(value)
            }
        }
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, name: &'static str, index: u32, variant: &'static str, value: &T) -> Result<(), Error> {
        let value = self.builder().serialize_newtype_variant(name, index, variant, value)?;
        self.value(value)
    }

    fn collect_str<T: ?Sized + fmt::Display>(self, value: &T) -> Result<(), Error> {
        self.room.comma(self.comma);
        self.room.ascii(*b"\"");
        Pieces::write(self.room, Strings::Quoted, value)?;
        self.room.ascii(*b"\":");
        Ok(())
    }

    #[inline]
    fn is_human_readable(&self) -> bool {
        self.questions.answer()
    }
}

/// An array or an object that a type writes as a key. It only works as a key if it represents the text of a string, a
/// number or a boolean, which a struct from another crate can do.
pub(super) struct Built<K, B> {
    /// The key.
    key: K,
    /// The parts so far.
    built: B,
}

/// Implements serde's traits for the parts of a key.
macro_rules! serialize_parts {
    ($($name:ident $built:ident $method:ident($($key:ident: $type:ty)?);)*) => {$(
        impl ser::$name for Built<KeySerializer<'_, '_>, $built> {
            type Ok = ();
            type Error = Error;

            fn $method<T: ?Sized + Serialize>(&mut self, $($key: $type,)? part: &T) -> Result<(), Error> {
                ser::$name::$method(&mut self.built, $($key,)? part)
            }

            fn end(self) -> Result<(), Error> {
                self.key.value(ser::$name::end(self.built)?)
            }
        }
    )*};
}

serialize_parts! {
    SerializeSeq SerializeArray serialize_element();
    SerializeTuple SerializeArray serialize_element();
    SerializeTupleStruct SerializeArray serialize_field();
    SerializeTupleVariant SerializeArray serialize_field();
    SerializeStruct SerializeObject serialize_field(key: &'static str);
    SerializeStructVariant SerializeObject serialize_field(key: &'static str);
}

impl ser::SerializeMap for Built<KeySerializer<'_, '_>, SerializeObject> {
    type Ok = ();
    type Error = Error;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Error> {
        self.built.serialize_key(key)
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
        self.built.serialize_value(value)
    }

    fn end(self) -> Result<(), Error> {
        self.key.value(ser::SerializeMap::end(self.built)?)
    }
}
