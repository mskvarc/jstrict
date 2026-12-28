//! What the writer needs to know about a value.
//!
//! A [`ValueRef`](crate::ValueRef) refers either to a [`Value`] or to a node of a document, and all parts of a value
//! give the same answer to that question. So the writer doesn't ask it again for every item. It asks once, and is
//! compiled for each [`Representation`]: a `&Value` here, and a node in `nodes`.

use crate::{
    value::{ObjectMembers, Str, Value},
    write::buffer::Buffer,
};
use core::{fmt, slice};

/// A value whose parts can be reached without asking what kind of reference it is.
pub(super) trait Representation<'a>: Copy {
    /// Iterates over the items of an array.
    type Items: Iterator<Item = Self>;
    /// The key of a member.
    type Key;
    /// Iterates over the members of an object, as pairs of key and value.
    type Members: Iterator<Item = (Self::Key, Self)>;

    /// Returns the parts of an array or an object, or `None` for any other value.
    fn container(self) -> Option<Open<'a, Self>>;

    /// Adds a value without parts. It adds nothing for an array or an object.
    fn add<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error>;

    /// Adds what comes before a member, its key and the colon, without whitespace.
    #[inline]
    fn add_member<'r>(before: u8, key: Self::Key, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        let buffer = buffer.ascii(out, [before])?;
        Self::add_key(key, buffer, out)?.ascii(out, *b":")
    }

    /// Adds a key.
    fn add_key<'r>(key: Self::Key, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error>;
}

/// An open array or object, with its remaining parts.
pub(super) enum Open<'a, S: Representation<'a>> {
    /// The items of an array.
    Array(S::Items),
    /// The members of an object.
    Object(S::Members),
}

impl<'a, S: Representation<'a>> Open<'a, S> {
    /// Returns the bracket that it starts with.
    #[inline]
    pub(super) fn opening(&self) -> u8 {
        match self {
            Open::Array(_) => b'[',
            Open::Object(_) => b'{',
        }
    }

    /// Returns the bracket that it ends with.
    #[inline]
    pub(super) fn closing(&self) -> u8 {
        match self {
            Open::Array(_) => b']',
            Open::Object(_) => b'}',
        }
    }
}

impl<'a> Representation<'a> for &'a Value {
    type Items = slice::Iter<'a, Value>;
    type Key = &'a Str;
    type Members = ObjectMembers<'a>;

    #[inline]
    fn container(self) -> Option<Open<'a, &'a Value>> {
        match self {
            Value::Array(array) => Some(Open::Array(array.iter())),
            Value::Object(object) => Some(Open::Object(object.members())),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
        }
    }

    #[inline]
    fn add<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        match self {
            Value::Null => buffer.ascii(out, *b"null"),
            Value::Bool(true) => buffer.ascii(out, *b"true"),
            Value::Bool(false) => buffer.ascii(out, *b"false"),
            Value::Number(number) => buffer.stored_text(out, number.text()),
            Value::String(string) => buffer.stored_string(out, string.text()),
            Value::Array(_) | Value::Object(_) => Ok(buffer),
        }
    }

    #[inline]
    fn add_member<'r>(before: u8, key: &Str, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        buffer.stored_key(out, before, key.text())
    }

    #[inline]
    fn add_key<'r>(key: &Str, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        buffer.stored_string(out, key.text())
    }
}
