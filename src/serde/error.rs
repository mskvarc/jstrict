//! Turns serde's errors into the error of the crate.
//!
//! When something doesn't fit a type, serde's own messages show the contents of a string. The string could be a secret,
//! so the messages here use the wording of [`ShapeError`](crate::ShapeError) instead, which doesn't show it. Each one
//! that serde asks for by name also has a form without anything from the JSON, for [`Redacted`](crate::Redacted).

use crate::{
    error::{Error, RedactedMessage, TypeMessage},
    message::start_of,
    number::NumberBuf,
    serde::recognition::text_of_error,
};
use alloc::{borrow::Cow, format, string::ToString};
use core::fmt;
use serde_core::{
    de::{self, Unexpected, value},
    ser,
};

/// The message for a type whose `Display` fails without a reason. serde would panic there.
pub(super) const NOT_DISPLAYED: &str = "a type that is written as its text has failed to display itself";

impl ser::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Error {
        let text = text_of_error(message.to_string()).into_boxed_str();
        Error::from_serde(TypeMessage::new(text, RedactedMessage::Unknown))
    }
}

/// Creates the error with the message `text`, which has nothing from the JSON.
fn without_json(text: fmt::Arguments<'_>) -> Error {
    Error::from_serde(TypeMessage::new(text.to_string().into(), RedactedMessage::Same))
}

/// Creates the error with the message `text`, and with `redacted` as the same without anything from the JSON.
fn with_json(text: fmt::Arguments<'_>, redacted: fmt::Arguments<'_>) -> Error {
    let redacted = RedactedMessage::Other(redacted.to_string().into());
    Error::from_serde(TypeMessage::new(text.to_string().into(), redacted))
}

impl de::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Error {
        <Error as ser::Error>::custom(message)
    }

    fn invalid_type(found: Unexpected<'_>, expected: &dyn de::Expected) -> Error {
        with_json(
            format_args!("expected {expected}, found {}", FoundInJson(found)),
            format_args!("expected {expected}, found {}", KindInJson(found)),
        )
    }

    fn invalid_value(found: Unexpected<'_>, expected: &dyn de::Expected) -> Error {
        <Error as de::Error>::invalid_type(found, expected)
    }

    fn invalid_length(length: usize, expected: &dyn de::Expected) -> Error {
        let of_serde: value::Error = de::Error::invalid_length(length, expected);
        without_json(format_args!("{of_serde}"))
    }

    fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Error {
        let of_serde: value::Error = de::Error::unknown_variant(&shortened(variant), expected);
        with_json(format_args!("{of_serde}"), format_args!("unknown variant{}", ExpectedNames(expected)))
    }

    fn unknown_field(field: &str, expected: &'static [&'static str]) -> Error {
        let of_serde: value::Error = de::Error::unknown_field(&shortened(field), expected);
        with_json(format_args!("{of_serde}"), format_args!("unknown field{}", ExpectedNames(expected)))
    }

    fn missing_field(field: &'static str) -> Error {
        let of_serde: value::Error = de::Error::missing_field(field);
        without_json(format_args!("{of_serde}"))
    }

    fn duplicate_field(field: &'static str) -> Error {
        let of_serde: value::Error = de::Error::duplicate_field(field);
        without_json(format_args!("{of_serde}"))
    }
}

/// The names of the fields or variants that a type has, after what's wrong with another one.
struct ExpectedNames(&'static [&'static str]);

impl fmt::Display for ExpectedNames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, name) in self.0.iter().enumerate() {
            f.write_str(if position == 0 { ", expected " } else { " or " })?;
            write!(f, "`{name}`")?;
        }
        Ok(())
    }
}

/// Describes what a type found by its kind alone.
struct KindInJson<'a>(Unexpected<'a>);

impl fmt::Display for KindInJson<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Unexpected::Bool(_) => f.write_str("a boolean"),
            Unexpected::Unsigned(_) | Unexpected::Signed(_) | Unexpected::Float(_) => f.write_str("a number"),
            // A type can pass any text of its own here.
            Unexpected::Other(_) => f.write_str("something else"),
            Unexpected::Str(_)
            | Unexpected::Char(_)
            | Unexpected::Bytes(_)
            | Unexpected::Seq
            | Unexpected::Map
            | Unexpected::Unit
            | Unexpected::Option
            | Unexpected::NewtypeStruct
            | Unexpected::Enum
            | Unexpected::UnitVariant
            | Unexpected::NewtypeVariant
            | Unexpected::TupleVariant
            | Unexpected::StructVariant => FoundInJson(self.0).fmt(f),
        }
    }
}

/// Returns `name`, or only the start of it if it's long.
fn shortened(name: &str) -> Cow<'_, str> {
    match start_of(name) {
        Some(start) => Cow::Owned(format!("{start}...")),
        None => Cow::Borrowed(name),
    }
}

/// Describes what a type found and didn't expect, in JSON terms.
struct FoundInJson<'a>(Unexpected<'a>);

impl fmt::Display for FoundInJson<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Unexpected::Bool(bool) => write!(f, "{bool}"),
            Unexpected::Unsigned(integer) => write!(f, "{integer}"),
            Unexpected::Signed(integer) => write!(f, "{integer}"),
            Unexpected::Float(float) => match NumberBuf::try_from(float) {
                Ok(number) => write!(f, "{number}"),
                Err(error) => write!(f, "{error}"),
            },
            Unexpected::Str(_) | Unexpected::Char(_) => f.write_str("a string"),
            Unexpected::Bytes(_) => f.write_str("bytes"),
            Unexpected::Seq => f.write_str("an array"),
            Unexpected::Map => f.write_str("an object"),
            Unexpected::Unit | Unexpected::Option => f.write_str("null"),
            // JSON has no newtype structs, so this is a number whose text is in a buffer.
            Unexpected::NewtypeStruct => f.write_str(
                "a number that no f64 and no integer of 64 bits stands for (behind `flatten` and in an untagged enum only `Deserializer::rounded` gives a rounded one)",
            ),
            Unexpected::Enum
            | Unexpected::UnitVariant
            | Unexpected::NewtypeVariant
            | Unexpected::TupleVariant
            | Unexpected::StructVariant
            | Unexpected::Other(_) => write!(f, "{}", self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::error::{Error, ErrorKind};
    use alloc::{format, string::ToString};
    use serde_core::de::{Error as _, Unexpected};

    #[test]
    fn an_error_of_a_type_shows_its_own_text() {
        let error = Error::missing_field("port");
        assert_eq!(error.to_string(), "missing field `port`");
        assert_eq!((error.kind(), error.location()), (ErrorKind::Serde, None));
        assert!(error.parse_error().is_none());
    }

    #[test]
    fn what_was_found_is_shown_unless_it_is_a_text() {
        let found = |found: Unexpected<'_>| {
            let messages = [Error::invalid_type(found, &"a date"), Error::invalid_value(found, &"a date")].map(|error| error.to_string());
            assert_eq!(messages[0], messages[1]);
            messages[0].strip_prefix("expected a date, found ").unwrap().to_string()
        };
        for secret in [Unexpected::Str("hunter2"), Unexpected::Char('h')] {
            assert_eq!(found(secret), "a string");
        }
        assert_eq!(found(Unexpected::Bytes(b"hunter2")), "bytes");
        assert_eq!(found(Unexpected::Bool(true)), "true");
        assert_eq!(found(Unexpected::Signed(-7)), "-7");
        assert_eq!(found(Unexpected::Float(1.0)), "1");
        assert_eq!(found(Unexpected::Map), "an object");
        assert_eq!(found(Unexpected::Unit), "null");
    }

    #[test]
    fn a_redacted_message_has_the_names_of_the_type_and_nothing_else() {
        let redacted = |error: Error| error.redacted().to_string();
        assert_eq!(redacted(Error::missing_field("port")), "missing field `port`");
        assert_eq!(redacted(Error::duplicate_field("port")), "duplicate field `port`");
        assert_eq!(redacted(Error::invalid_length(3, &"a pair")), "invalid length 3, expected a pair");
        assert_eq!(
            redacted(Error::unknown_field("hunter2", &["port", "host"])),
            "unknown field, expected `port` or `host`"
        );
        assert_eq!(redacted(Error::unknown_variant("hunter2", &[])), "unknown variant");
        for (found, shown) in [
            (Unexpected::Bool(true), "a boolean"),
            (Unexpected::Unsigned(4711), "a number"),
            (Unexpected::Signed(-4711), "a number"),
            (Unexpected::Float(47.11), "a number"),
            (Unexpected::Str("hunter2"), "a string"),
            (Unexpected::Map, "an object"),
            (Unexpected::Other("hunter2"), "something else"),
        ] {
            assert_eq!(redacted(Error::invalid_type(found, &"a date")), format!("expected a date, found {shown}"));
        }
        assert_eq!(redacted(Error::custom("hunter2")), "a value that a type of the program does not accept");
    }

    #[test]
    fn a_name_that_a_type_does_not_know_is_shown_up_to_a_length() {
        assert_eq!(Error::unknown_field("prot", &["port"]).to_string(), "unknown field `prot`, expected `port`");
        let long = "é".repeat(101);
        let shown = format!("unknown variant `{}...`, expected `A`", "é".repeat(100));
        assert_eq!(Error::unknown_variant(&long, &["A"]).to_string(), shown);
    }
}
