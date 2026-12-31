//! Passes JSON through serde as its text.
//!
//! serde has no number type that keeps every digit, and it can't handle a value of any depth without recursion. So a
//! number or a container of the crate goes to the crate's own serializer as a struct with a private name, whose only
//! field is the JSON as text. `serde_json` and sonic-rs do the same with their types that keep the text of a document,
//! and this module knows their names too.
//!
//! The name is written in code and never comes from data. A map that has one of these names as a key stays a map.

use crate::{
    error::Error,
    number::NumberBuf,
    parse::ParseError,
    value::{Str, Value},
    value_ref::ValueRef,
};
use alloc::borrow::Cow;
use core::any;
use serde_core::{Serialize, Serializer, ser::Error as _};

/// The struct name that the crate's own types use.
///
/// Another format may write the name out or refuse it. So only a serializer or deserializer that
/// [`recognition`](crate::serde::recognition) has found to be the crate's own gets to see it, or a buffer of serde that
/// has the crate's error type.
pub(super) const NAME: &str = "jstrict::Value";

/// The name a [`NumberBuf`] uses to ask a deserializer for a number. The key of an object counts as a string under
/// [`NAME`]. Under this name it counts as the number that it spells.
pub(super) const NUMBER_NAME: &str = "jstrict::Number";

/// The name a [`RawValue`](crate::RawValue) uses to ask a deserializer for the text of a value. Under this name a
/// string comes with its quotation marks and escapes, and under [`NAME`] it doesn't.
pub(super) const RAW_NAME: &str = "jstrict::RawValue";

/// Whether one of the crate's types asks a deserializer for JSON by this name.
pub(super) fn is_asked_for_by(name: &str) -> bool {
    [NAME, NUMBER_NAME, RAW_NAME].contains(&name)
}

/// The structs of other crates whose only field is JSON as text. These are the number and the raw value of
/// `serde_json`, and the same two of sonic-rs.
const OTHER_NAMES: [&str; 4] = [
    "$serde_json::private::Number",
    "$serde_json::private::RawValue",
    "$sonic_rs::private::JsonNumber",
    "$sonic_rs::LazyValue",
];

/// What a struct that a type writes stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Struct {
    /// Its fields.
    Fields,
    /// The JSON whose text it holds, under the name that the crate's own types use.
    OwnText,
    /// The JSON whose text it holds, from a type of another crate. That text can have whitespace in it or not be JSON
    /// at all.
    OtherText,
}

impl Struct {
    /// Returns what the struct `name` stands for.
    ///
    /// # Errors
    ///
    /// Fails if the name starts with `$` and isn't known. Such a name tells a serializer to write the struct in a
    /// special way. jstrict doesn't know what this one means, and writing an object with its fields could be wrong.
    pub(super) fn named(name: &str) -> Result<Struct, Error> {
        if name == NAME {
            Ok(Struct::OwnText)
        } else if !name.starts_with('$') {
            Ok(Struct::Fields)
        } else if OTHER_NAMES.contains(&name) {
            Ok(Struct::OtherText)
        } else {
            Err(Error::custom(format_args!(
                "the name `{name}` marks a struct for a serializer that jstrict does not know, so convert it first, for example with `serialize_with`"
            )))
        }
    }
}

/// The text of a number or a [`RawValue`](crate::RawValue) on its way to a serializer, under [`NAME`]. It's written as
/// a string.
pub(super) struct CheckedText<'a>(pub(super) &'a str);

impl Serialize for CheckedText<'_> {
    #[inline]
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

/// The same for a container. Its text is compact, whatever whitespace the source of the document has.
pub(super) struct CompactText<'a>(pub(super) ValueRef<'a>);

impl Serialize for CompactText<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

/// Whether `T` is [`CheckedText`] or [`CompactText`], which means that the text comes straight from one of the crate's
/// types.
///
/// The name of the struct isn't enough to tell. A wrapper around a serializer passes that name on, but it hands over a
/// type of its own instead of these two, and with that type it can change every string. The text then has to be parsed
/// like the text of another crate.
///
/// This compares type names, which the compiler knows, so nothing is left to do at run time. The standard library
/// doesn't promise what a type name looks like, or that no other type has the same one. Today it's the whole path, and
/// the only other type with that path is the one in another release of this crate. If these types ever lose their
/// names, a text gets parsed that could have been copied, which is only extra work. If a type around one of them ever
/// gets the same name, the text of a wrapper gets copied without being parsed, and it may not be JSON. It's a `str`
/// either way, so memory safety isn't at risk. The tests would catch such a change.
#[inline]
pub(super) fn is_own_text<T: ?Sized>() -> bool {
    let name = any::type_name::<T>();
    name == any::type_name::<CheckedText<'_>>() || name == any::type_name::<CompactText<'_>>()
}

/// Returns the JSON text of `value` for a type that reads it. If the value is part of a document, that's the text as
/// written, and otherwise it's what `Display` writes.
pub(super) fn of(value: ValueRef<'_>) -> Cow<'_, str> {
    value.source().map_or_else(|| Cow::Owned(value.to_string()), Cow::Borrowed)
}

/// Parses `text` into a value. Most of these texts are numbers, so it tries that first and only runs the whole parser
/// if it has to.
pub(super) fn parse(text: &[u8]) -> Result<Value, ParseError> {
    let number = str::from_utf8(text).ok().and_then(|text| text.parse::<NumberBuf>().ok());
    number.map_or_else(|| Value::parse(text), |number| Ok(number.into()))
}

/// Returns the value whose JSON text is the string `field`.
pub(super) fn read(field: Value) -> Result<Value, Error> {
    let text = Str::try_from(field).map_err(|error| Error::custom(format_args!("a raw JSON value has no text: {error}")))?;
    parse(text.as_bytes()).map_err(|error| Error::custom(format_args!("a raw JSON value has a text that is not JSON: {error}")))
}

#[cfg(test)]
mod tests {
    use crate::serde::json_text::{CheckedText, CompactText, Struct, is_own_text, read};

    #[test]
    fn a_struct_is_known_by_its_whole_name() {
        assert_eq!(Struct::named("jstrict::Value").ok(), Some(Struct::OwnText));
        assert_eq!(Struct::named("$serde_json::private::Number").ok(), Some(Struct::OtherText));
        for name in ["", "Number", "jstrict::Value2", "serde_json::private::Number"] {
            assert_eq!(Struct::named(name).ok(), Some(Struct::Fields), "{name}");
        }
        for name in ["$", "$serde_json::private::Other", "$__toml_private_Datetime"] {
            assert!(Struct::named(name).is_err(), "{name}");
        }
    }

    #[test]
    fn a_type_around_the_text_of_the_crate_is_another_one() {
        struct Around<T>(T);

        assert!(is_own_text::<CheckedText<'static>>());
        assert!(is_own_text::<CompactText<'static>>());
        assert!(!is_own_text::<&CheckedText<'_>>());
        assert!(!is_own_text::<Around<CompactText<'_>>>());
        assert!(!is_own_text::<str>());
    }

    #[test]
    fn only_a_string_with_json_in_it_is_a_text() {
        assert_eq!(read("[1.50]".into()).map(|value| value.to_string()).as_deref(), Ok("[1.50]"));
        assert!(read("[1.50".into()).is_err());
        assert!(read(7.into()).is_err());
    }
}
