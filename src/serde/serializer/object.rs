//! Builds an object member by member.

use crate::{
    error::Error,
    serde::{
        capacity::capacity,
        depth::Depth,
        map_error::MapError,
        serializer::{Becomes, Serializer},
    },
    value::{Object, Str, Value},
};
use serde_core::{
    Serialize,
    ser::{self, Error as _},
};

/// An object that a [`Serializer`] is building, for a map or a struct.
///
/// You only need the name of this type if you write a wrapper around the serializer and have to store one.
///
/// ```
/// use jstrict::{Serializer, json};
/// use serde::{Serializer as _, ser::SerializeMap};
///
/// let mut map = Serializer::new().serialize_map(None)?;
/// map.serialize_entry("a", &1)?;
/// assert_eq!(map.end()?, json!({"a": 1}));
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Debug)]
pub struct SerializeObject {
    /// The members so far.
    members: Object,
    /// The key whose value comes next, if there is one.
    key: Option<Str>,
    /// The depth of the values.
    depth: Depth,
    /// What the object turns into when it's done.
    becomes: Becomes,
}

impl SerializeObject {
    /// Creates an empty object that expects `len` members, with their values at `depth`.
    pub(super) fn new(becomes: Becomes, depth: Depth, len: Option<usize>) -> SerializeObject {
        SerializeObject {
            members: Object::with_capacity(capacity(len)),
            key: None,
            depth,
            becomes,
        }
    }

    /// Appends a member.
    fn push<T: ?Sized + Serialize>(&mut self, key: impl Into<Str>, value: &T) -> Result<(), Error> {
        self.members.push(key, value.serialize(Serializer::at(self.depth))?);
        Ok(())
    }

    /// Returns what the object turns into. Fails if the last key has no value.
    fn finish(self) -> Result<Value, Error> {
        if self.key.is_some() {
            return Err(Error::custom(MapError::LastKeyHasNoValue));
        }
        self.becomes.finish(self.members.into())
    }
}

/// Returns the string for a key that a type has written as `key`.
///
/// A number or a boolean becomes its text, as in `serde_json`, so that a map with numbers as keys can be written as
/// JSON.
pub(in crate::serde) fn key_of(key: Value) -> Result<Str, Error> {
    match key {
        Value::String(text) => Ok(text),
        Value::Number(number) => Ok(number.as_str().into()),
        Value::Bool(bool) => Ok(if bool { "true" } else { "false" }.into()),
        Value::Null | Value::Array(_) | Value::Object(_) => Err(Error::custom(MapError::KeyIs(key.kind()))),
    }
}

/// Implements serde's traits for the fields of a struct.
macro_rules! serialize_fields {
    ($($name:ident)*) => {$(
        impl ser::$name for SerializeObject {
            type Ok = Value;
            type Error = Error;

            fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Error> {
                self.push(key, value)
            }

            fn end(self) -> Result<Value, Error> {
                self.finish()
            }
        }
    )*};
}

serialize_fields!(SerializeStruct SerializeStructVariant);

impl ser::SerializeMap for SerializeObject {
    type Ok = Value;
    type Error = Error;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Error> {
        if self.key.is_some() {
            return Err(Error::custom(MapError::NoValue));
        }
        self.key = Some(key_of(key.serialize(Serializer::at(self.depth))?)?);
        Ok(())
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
        let key = self.key.take().ok_or_else(|| Error::custom(MapError::NoKey))?;
        self.push(key, value)
    }

    fn end(self) -> Result<Value, Error> {
        self.finish()
    }
}
