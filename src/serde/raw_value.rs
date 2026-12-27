//! [`RawValue`] through serde.
//!
//! When both sides are jstrict, the text itself is passed along. Any other format gets the value that the text
//! represents. A wrapper around a serializer or deserializer of the crate counts as jstrict if it forwards
//! `is_human_readable`, and as another format if it doesn't.
//!
//! A wrapper can swap the text from jstrict for one of its own. So whatever a type reads is checked again, and no
//! [`RawValue`] comes out of here that isn't JSON. A text that is written through a wrapper is parsed first, and what
//! gets written is the value it represents.

use crate::{
    document::Document,
    raw_value::RawValue,
    serde::{
        json_text::{self, CheckedText},
        recognition::Peer,
    },
    value::Value,
};
use alloc::{borrow::ToOwned, boxed::Box, string::String, vec::Vec};
use core::fmt;
use serde_core::{
    Deserialize,
    Deserializer,
    Serialize,
    Serializer,
    de::{Error, Visitor},
    ser::Error as _,
};

/// The error for a reference to a text that nothing owns.
const NOT_IN_A_DOCUMENT: &str = "a `&RawValue` is a part of a document of jstrict, so read a `Box<RawValue>` from anything else";

impl Serialize for RawValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match Peer::of(|| serializer.is_human_readable()) {
            Peer::Jstrict => serializer.serialize_newtype_struct(json_text::NAME, &CheckedText(self.as_str())),
            Peer::Text | Peer::Binary => Document::parse(self.as_str()).map_err(S::Error::custom)?.serialize(serializer),
        }
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for &'a RawValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<&'a RawValue, D::Error> {
        match Peer::of(|| deserializer.is_human_readable()) {
            Peer::Jstrict => deserializer.deserialize_newtype_struct(json_text::RAW_NAME, Borrowed),
            Peer::Text | Peer::Binary => Err(D::Error::custom(NOT_IN_A_DOCUMENT)),
        }
    }
}

impl<'de> Deserialize<'de> for Box<RawValue> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Box<RawValue>, D::Error> {
        match Peer::of(|| deserializer.is_human_readable()) {
            Peer::Jstrict => deserializer.deserialize_newtype_struct(json_text::RAW_NAME, Owned),
            Peer::Text | Peer::Binary => Value::deserialize(deserializer).map(|value| Box::from(&value)),
        }
    }
}

/// Checks that these bytes are JSON text and returns them as a [`RawValue`]. Only jstrict hands over bytes, because
/// JSON has none.
fn check<E: Error>(bytes: &[u8]) -> Result<&RawValue, E> {
    RawValue::parse_bytes(bytes).map_err(|error| E::custom(format_args!("{error:#}")))
}

/// Borrows the text from a document.
struct Borrowed;

impl<'de> Visitor<'de> for Borrowed {
    type Value = &'de RawValue;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a part of a document")
    }

    fn visit_borrowed_bytes<E: Error>(self, text: &'de [u8]) -> Result<&'de RawValue, E> {
        check(text)
    }

    fn visit_bytes<E: Error>(self, _text: &[u8]) -> Result<&'de RawValue, E> {
        Err(E::custom(NOT_IN_A_DOCUMENT))
    }
}

/// Copies the text of a part of a document, or keeps the text that was written for a part of a value.
struct Owned;

impl Visitor<'_> for Owned {
    type Value = Box<RawValue>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bytes<E: Error>(self, text: &[u8]) -> Result<Box<RawValue>, E> {
        check(text).map(ToOwned::to_owned)
    }

    fn visit_byte_buf<E: Error>(self, text: Vec<u8>) -> Result<Box<RawValue>, E> {
        let text = String::from_utf8(text).map_err(E::custom)?;
        text.try_into().map_err(|error| E::custom(format_args!("{error:#}")))
    }
}
