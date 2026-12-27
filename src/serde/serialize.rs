//! Writes the crate's types to any format.
//!
//! When both sides are jstrict, numbers and containers are passed along as their text, so every digit survives and no
//! value is too deep. Another format gets the parts one by one, and each number as a Rust number with the same value.

use crate::{
    document::Document,
    number::{Number, NumberBuf},
    serde::{
        depth::Depth,
        json_text::{self, CheckedText, CompactText},
        plain_number::{Decimals, NoPlainNumber, PlainInteger},
        recognition::{Peer, is_own_error},
    },
    value::{Array, Object, Str, Value},
    value_ref::{ArrayRef, ObjectRef, ValueRef, View},
};
use serde_core::{Serialize, Serializer, ser::Error as _};

impl Serialize for ValueRef<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Part::new(*self, Decimals::Exact).serialize(serializer)
    }
}

/// A value on its way to a format that takes the parts one by one.
pub(super) struct Part<'a> {
    /// The value.
    value: ValueRef<'a>,
    /// How many containers are around it.
    depth: Depth,
    /// What becomes of a number that no Rust number stands for.
    decimals: Decimals,
}

impl<'a> Part<'a> {
    /// The whole of `value`.
    pub(super) const fn new(value: ValueRef<'a>, decimals: Decimals) -> Part<'a> {
        Part {
            value,
            depth: Depth::of_a_value(),
            decimals,
        }
    }
}

impl Serialize for Part<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let decimals = self.decimals;
        let depth = || self.depth.deeper().map_err(S::Error::custom);
        match self.value.view() {
            View::Null => serializer.serialize_unit(),
            View::Bool(bool) => serializer.serialize_bool(bool),
            View::Number(number) => serialize_number(number, decimals, serializer),
            View::String(string) => serializer.serialize_str(string),
            View::Array(_) | View::Object(_) if Peer::of(|| serializer.is_human_readable()) == Peer::Jstrict => {
                serializer.serialize_newtype_struct(json_text::NAME, &CompactText(self.value))
            }
            View::Array(items) => {
                let depth = depth()?;
                serializer.collect_seq(items.iter().map(|value| Part { value, depth, decimals }))
            }
            View::Object(members) => {
                let depth = depth()?;
                serializer.collect_map(members.iter().map(|(key, value)| (key, Part { value, depth, decimals })))
            }
        }
    }
}

/// Writes `number` as its text if jstrict is on the other side, and otherwise as a number of Rust.
pub(super) fn serialize_number<S: Serializer>(number: &Number, decimals: Decimals, serializer: S) -> Result<S::Ok, S::Error> {
    // A buffer of serde passes the name of a newtype struct on, so the text gets through it to jstrict.
    let keeps_the_text = || Peer::of(|| serializer.is_human_readable()) == Peer::Jstrict || is_own_error::<S::Error>(S::Error::custom);
    let float = match (PlainInteger::of(number), decimals) {
        // The same text comes back from such an integer, so it doesn't matter who gets it.
        (Some(PlainInteger::U64(integer)), _) => return serializer.serialize_u64(integer),
        (Some(PlainInteger::I64(integer)), _) => return serializer.serialize_i64(integer),
        // A buffer can't hold 128-bit integers.
        (Some(PlainInteger::U128(_) | PlainInteger::I128(_)) | None, _) if keeps_the_text() => {
            return serializer.serialize_newtype_struct(json_text::NAME, &CheckedText(number.as_str()));
        }
        (Some(PlainInteger::U128(integer)), _) => return serializer.serialize_u128(integer),
        (Some(PlainInteger::I128(integer)), _) => return serializer.serialize_i128(integer),
        (None, Decimals::Exact) => number.to_f64(),
        (None, Decimals::Rounded) => number.to_f64_rounded(),
    };
    serializer.serialize_f64(float.ok_or_else(|| S::Error::custom(NoPlainNumber(number)))?)
}

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_number(self, Decimals::Exact, serializer)
    }
}

impl Serialize for NumberBuf {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl Serialize for Str {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self)
    }
}

/// Implements `Serialize` for a type by borrowing it as a [`ValueRef`].
macro_rules! serialize_by_reference {
    ($($name:ty)*) => {$(
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                ValueRef::from(self).serialize(serializer)
            }
        }
    )*};
}

serialize_by_reference!(Value Document Array Object);

/// Implements `Serialize` for a borrowed array or object by turning it into a [`ValueRef`].
macro_rules! serialize_references {
    ($($name:ident)*) => {$(
        impl Serialize for $name<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                ValueRef::from(*self).serialize(serializer)
            }
        }
    )*};
}

serialize_references!(ArrayRef ObjectRef);
