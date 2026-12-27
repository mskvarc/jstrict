//! One error for everything that can go wrong in the crate.
//!
//! Each method returns the narrowest error it can have. [`Error`] is what they all convert into, for a function that
//! does several things. The functions that go through serde return it too.

#[cfg(feature = "serde")]
mod type_message;

#[cfg(feature = "serde")]
pub(crate) use crate::error::type_message::{RedactedMessage, TypeMessage};

#[cfg(feature = "serde")]
use crate::message::write_location;
use crate::{
    canonical::error::CanonicalError,
    location::Location,
    message::write_debug,
    number::{InvalidNumber, NonFinite},
    parse::ParseError,
    shape_error::ShapeError,
};
use alloc::boxed::Box;
#[cfg(feature = "serde")]
use alloc::format;
use core::{convert::Infallible, error, fmt};

/// Any error of the crate.
///
/// Every other error converts into it, so a function that parses, reads and writes can return one `Result` and use `?`
/// throughout. The functions that go through serde return it directly.
///
/// `Display` writes the message of the error inside. If the error knows its location, the message ends with it, and
/// `{error:#}` leaves it out.
///
/// # What a message can contain
///
/// Messages end up in logs, so they never show the contents of a string, with or without quotes. They can show a key, a
/// number, a boolean, the name of a field or variant that your type doesn't have, the character or escape where a text
/// stops being JSON, and a word that was probably meant as a literal, such as `True`. A key or a number is cut off
/// after 100 characters. Whatever your own code says is passed on as it is, in [`ShapeError::custom`] and in your
/// `Deserialize` impls.
///
/// The error inside has the details. [`ShapeError::key`] and [`ShapeError::number`], for example, return the whole key
/// or number. An error of the kind [`Serde`](ErrorKind::Serde) only has a message and a location. If you need to know
/// which field is missing, read it with [`read_required`](crate::ValueRef::read_required).
///
/// ```
/// use jstrict::{Document, Error, canonical};
///
/// fn sign(text: &str) -> Result<(String, String), Error> {
///     let doc = Document::parse(text)?;
///     let id = doc.read_required("id")?;
///     Ok((id, canonical::to_string(&doc)?))
/// }
///
/// if let Err(error) = sign("{\n  \"id\": 7\n}") {
///     assert_eq!(
///         error.to_string(),
///         "expected a string, found a number at line 2, column 9"
///     );
///     assert_eq!(format!("{error:#}"), "expected a string, found a number");
/// }
/// ```
///
/// # In your own error type
///
/// Only the functions that go through serde return an `Error`. All the others return something narrower, such as a
/// [`ParseError`] from [`Document::parse`](crate::Document::parse) or a [`ShapeError`] from
/// [`read_required`](crate::ValueRef::read_required). `?` converts once and not twice, so a `From<jstrict::Error>`
/// alone doesn't cover those. Give your error type a `From` for each error that your functions meet:
///
/// ```
/// use jstrict::{Document, ParseError, ShapeError};
/// use std::{fs, io};
///
/// #[derive(Debug)]
/// enum ConfigError {
///     File(io::Error),
///     Json(jstrict::Error),
/// }
///
/// impl From<io::Error> for ConfigError {
///     fn from(error: io::Error) -> ConfigError {
///         ConfigError::File(error)
///     }
/// }
///
/// impl From<ParseError> for ConfigError {
///     fn from(error: ParseError) -> ConfigError {
///         ConfigError::Json(error.into())
///     }
/// }
///
/// impl From<ShapeError> for ConfigError {
///     fn from(error: ShapeError) -> ConfigError {
///         ConfigError::Json(error.into())
///     }
/// }
///
/// fn port(path: &str) -> Result<u16, ConfigError> {
///     let doc = Document::parse_owned(fs::read(path)?)?;
///     Ok(doc.read_required("port")?)
/// }
///
/// assert!(matches!(port("no such file"), Err(ConfigError::File(_))));
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Error {
    /// The error inside. The box keeps a `Result` small.
    held: Box<Held>,
}

/// What an [`Error`] holds.
#[derive(Clone, PartialEq, Eq)]
enum Held {
    /// From the parser.
    Parse(ParseError),
    /// From a lookup or a conversion.
    Shape(ShapeError),
    /// From canonical output.
    Canonical(CanonicalError),
    /// From a text that isn't a number.
    InvalidNumber(InvalidNumber),
    /// From a float that JSON has no number for.
    NonFinite(NonFinite),
    /// From a type with `Serialize` or `Deserialize`.
    #[cfg(feature = "serde")]
    Serde {
        /// What serde or the type says.
        message: TypeMessage,
        /// The location of the value it's about, if that is part of a document.
        location: Option<Location>,
    },
}

/// What an [`Error`] is about.
///
/// In a server, answer [`Parse`](ErrorKind::Parse) with 400. Answer [`Shape`](ErrorKind::Shape) and
/// [`Serde`](ErrorKind::Serde) with 422, because both mean that the JSON isn't what you asked for. If you want a 413
/// for a text that's too large, look at the kind of the [`ParseError`].
///
/// ```
/// use jstrict::{Error, ErrorKind, Value};
///
/// let error = Value::parse("[1,").map_err(Error::from);
/// assert_eq!(
///     error.map_err(|error| error.kind()).err(),
///     Some(ErrorKind::Parse)
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The text isn't JSON, or one of your options refuses it. [`Error::parse_error`] returns the [`ParseError`].
    Parse,
    /// The JSON doesn't have the shape that a lookup or a `TryFrom` conversion asked for. [`Error::shape_error`]
    /// returns the [`ShapeError`]. You get this kind for a wrong field when you read it yourself, and
    /// [`ErrorKind::Serde`] when `from_str` reads it.
    Shape,
    /// The value has no canonical text. [`Error::canonical_error`] returns the [`CanonicalError`].
    Canonical,
    /// The text isn't a number. [`Error::invalid_number`] returns the [`InvalidNumber`].
    InvalidNumber,
    /// The float is infinite or NaN, as [`NonFinite`] says.
    NonFinite,
    /// The JSON doesn't fit a type with `Deserialize`, or a type with `Serialize` holds something that JSON can't. Only
    /// the functions of the `serde` feature report it. You get this kind for a wrong field when `from_str` reads it,
    /// and [`ErrorKind::Shape`] when you read it yourself.
    Serde,
}

impl Error {
    /// An error with this message and no location yet.
    #[cfg(feature = "serde")]
    pub(crate) fn from_serde(message: TypeMessage) -> Error {
        Error::holding(Held::Serde { message, location: None })
    }

    /// Adds the location that `locate` finds, if the error comes from serde and doesn't have one yet.
    ///
    /// A type can put the message of an error about the same value into one of its own. That message already ends with
    /// the location, so it's removed there to keep it from showing up twice.
    #[cfg(feature = "serde")]
    pub(crate) fn or_at(mut self, locate: impl FnOnce() -> Option<Location>) -> Error {
        if let Held::Serde {
            message,
            location: location @ None,
        } = &mut *self.held
        {
            *location = locate();
            let end = location.map(|location| format!(" at {location}"));
            if let Some(without) = end.and_then(|end| message.text.strip_suffix(&*end)) {
                message.text = without.into();
            }
        }
        self
    }

    /// Wraps `held`.
    fn holding(held: Held) -> Error {
        Error { held: Box::new(held) }
    }

    /// Returns what the error is about.
    ///
    /// ```
    /// use jstrict::{Error, ErrorKind, json};
    ///
    /// if let Err(error) = json!([]).get_required("id").map_err(Error::from) {
    ///     assert_eq!(error.kind(), ErrorKind::Shape);
    /// }
    /// ```
    #[doc(alias = "classify")]
    #[doc(alias = "is_syntax")]
    #[doc(alias = "is_data")]
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        match &*self.held {
            Held::Parse(_) => ErrorKind::Parse,
            Held::Shape(_) => ErrorKind::Shape,
            Held::Canonical(_) => ErrorKind::Canonical,
            Held::InvalidNumber(_) => ErrorKind::InvalidNumber,
            Held::NonFinite(_) => ErrorKind::NonFinite,
            #[cfg(feature = "serde")]
            Held::Serde { .. } => ErrorKind::Serde,
        }
    }

    /// Returns the location in the text, or `None` if the JSON is a [`Value`](crate::Value) or the error isn't about
    /// JSON.
    ///
    /// ```
    /// use jstrict::{Error, Value};
    ///
    /// if let Err(error) = Value::parse("[1,\n}").map_err(Error::from) {
    ///     assert!(error.location().is_some());
    /// }
    /// ```
    #[doc(alias = "line")]
    #[doc(alias = "column")]
    #[must_use]
    pub fn location(&self) -> Option<Location> {
        match &*self.held {
            Held::Parse(error) => Some(error.location()),
            Held::Shape(error) => error.location(),
            Held::Canonical(error) => error.location(),
            Held::InvalidNumber(_) | Held::NonFinite(_) => None,
            #[cfg(feature = "serde")]
            Held::Serde { location, .. } => *location,
        }
    }

    /// Returns the parser's error if the text isn't JSON, or `None` if it's JSON and something else is wrong.
    ///
    /// ```
    /// use jstrict::{Error, ParseErrorKind, Value};
    ///
    /// if let Err(error) = Value::parse("[true").map_err(Error::from) {
    ///     let kind = error.parse_error().map(|error| error.kind());
    ///     assert_eq!(kind, Some(ParseErrorKind::UnexpectedEnd));
    /// }
    /// ```
    #[must_use]
    pub fn parse_error(&self) -> Option<&ParseError> {
        match &*self.held {
            Held::Parse(error) => Some(error),
            Held::Shape(_) | Held::Canonical(_) | Held::InvalidNumber(_) | Held::NonFinite(_) => None,
            #[cfg(feature = "serde")]
            Held::Serde { .. } => None,
        }
    }

    /// Returns the error of a lookup or a `TryFrom` conversion, or `None` if something else is wrong.
    ///
    /// ```
    /// use jstrict::{Error, json};
    ///
    /// if let Err(error) = json!({}).get_required("id").map_err(Error::from) {
    ///     let missing = error.shape_error().and_then(|error| error.key());
    ///     assert_eq!(missing, Some("id"));
    /// }
    /// ```
    #[must_use]
    pub fn shape_error(&self) -> Option<&ShapeError> {
        match &*self.held {
            Held::Shape(error) => Some(error),
            Held::Parse(_) | Held::Canonical(_) | Held::InvalidNumber(_) | Held::NonFinite(_) => None,
            #[cfg(feature = "serde")]
            Held::Serde { .. } => None,
        }
    }

    /// Returns the error of canonical output, or `None` if something else is wrong.
    ///
    /// ```
    /// use jstrict::{Error, Value, canonical};
    ///
    /// fn sign(text: &str) -> Result<String, Error> {
    ///     Ok(canonical::to_string(&Value::parse(text)?)?)
    /// }
    ///
    /// if let Err(error) = sign("[1e999]") {
    ///     let number = error.canonical_error().and_then(|error| error.number());
    ///     assert_eq!(number.map(|number| number.as_str()), Some("1e999"));
    /// }
    /// ```
    #[must_use]
    pub fn canonical_error(&self) -> Option<&CanonicalError> {
        match &*self.held {
            Held::Canonical(error) => Some(error),
            Held::Parse(_) | Held::Shape(_) | Held::InvalidNumber(_) | Held::NonFinite(_) => None,
            #[cfg(feature = "serde")]
            Held::Serde { .. } => None,
        }
    }

    /// Returns the error of a text that isn't a number, or `None` if something else is wrong.
    ///
    /// ```
    /// use jstrict::{Error, NumberBuf};
    ///
    /// if let Err(error) = "12,5".parse::<NumberBuf>().map_err(Error::from) {
    ///     let offset = error.invalid_number().map(|error| error.offset());
    ///     assert_eq!(offset, Some(2));
    /// }
    /// ```
    #[must_use]
    pub fn invalid_number(&self) -> Option<&InvalidNumber> {
        match &*self.held {
            Held::InvalidNumber(error) => Some(error),
            Held::Parse(_) | Held::Shape(_) | Held::Canonical(_) | Held::NonFinite(_) => None,
            #[cfg(feature = "serde")]
            Held::Serde { .. } => None,
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_debug(f, self.kind(), self)
    }
}

/// `From` for each error of the crate.
macro_rules! holds {
    ($($error:ty => $variant:ident;)*) => {$(
        impl From<$error> for Error {
            fn from(error: $error) -> Error {
                Error::holding(Held::$variant(error))
            }
        }
    )*};
}

holds! {
    ParseError => Parse;
    ShapeError => Shape;
    CanonicalError => Canonical;
    InvalidNumber => InvalidNumber;
    NonFinite => NonFinite;
}

/// Never happens. `try_into()?` into a [`Value`](crate::Value) can't fail, and this lets you use it next to conversions
/// that can.
impl From<Infallible> for Error {
    fn from(never: Infallible) -> Error {
        match never {}
    }
}

impl Error {
    /// Writes the message of [`redacted`](Error::redacted).
    pub(crate) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.held {
            Held::Parse(error) => error.write_redacted(f),
            Held::Shape(error) => error.write_redacted(f),
            Held::Canonical(error) => error.write_redacted(f),
            // Neither of them shows anything of the text or the float.
            Held::InvalidNumber(_) | Held::NonFinite(_) => fmt::Display::fmt(self, f),
            #[cfg(feature = "serde")]
            Held::Serde { message, location } => {
                f.write_str(match &message.redacted {
                    RedactedMessage::Same => &message.text,
                    RedactedMessage::Other(redacted) => redacted,
                    RedactedMessage::Unknown => "a value that a type of the program does not accept",
                })?;
                write_location(f, *location, None)
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.held {
            Held::Parse(error) => fmt::Display::fmt(error, f),
            Held::Shape(error) => fmt::Display::fmt(error, f),
            Held::Canonical(error) => fmt::Display::fmt(error, f),
            Held::InvalidNumber(error) => fmt::Display::fmt(error, f),
            Held::NonFinite(error) => fmt::Display::fmt(error, f),
            #[cfg(feature = "serde")]
            Held::Serde { message, location } => {
                f.write_str(&message.text)?;
                write_location(f, *location, None)
            }
        }
    }
}

/// `source` is `None`, because the message is already that of the error inside. A report of the whole chain would print
/// it twice.
impl error::Error for Error {}

#[cfg(test)]
mod tests {
    #[cfg(feature = "serde")]
    use crate::serde::from_value;
    use crate::{
        canonical,
        document::Document,
        error::{Error, ErrorKind},
        kind::Kind,
        location::Location,
        number::{InvalidNumber, NonFinite},
        parse::ParseOptions,
        shape_error::ShapeError,
        span::Span,
        value::Value,
    };
    use alloc::{format, string::ToString};
    use core::error::Error as _;

    #[test]
    fn a_syntax_error_keeps_its_text_its_location_and_itself() {
        let parse = Value::parse("").unwrap_err();
        let error = Error::from(parse.clone());
        assert_eq!((error.kind(), error.location()), (ErrorKind::Parse, Some(parse.location())));
        assert_eq!(error.parse_error(), Some(&parse));
        assert_eq!(error.to_string(), parse.to_string());
        assert_eq!(format!("{error:#}"), format!("{parse:#}"));
        assert_eq!(format!("{error:?}"), format!("Parse(\"{parse}\")"));
        assert!(error.source().is_none());
    }

    #[test]
    fn every_error_of_the_crate_turns_into_one() {
        let location = Some(Location::new("[]", Span::new(0, 2)));
        let shape = ShapeError::wrong_kind(Kind::Object, Kind::Array, location);
        let twice = r#"{"a": 1, "a": 2}"#;
        let second = Some(Location::new(twice, Span::new(9, 12)));
        let canonical = canonical::to_string(&Document::parse(twice).unwrap()).unwrap_err();
        assert_eq!(Error::from(shape.clone()).shape_error(), Some(&shape));
        assert_eq!(Error::from(canonical.clone()).canonical_error(), Some(&canonical));
        assert!(Error::from(shape.clone()).canonical_error().is_none());
        assert!(Error::from(canonical.clone()).shape_error().is_none());
        let errors = [
            (Error::from(shape), ErrorKind::Shape, location),
            (Error::from(canonical), ErrorKind::Canonical, second),
            (Error::from(InvalidNumber::new(2)), ErrorKind::InvalidNumber, None),
            (Error::from(NonFinite::new()), ErrorKind::NonFinite, None),
        ];
        for (error, kind, location) in errors {
            assert_eq!((error.kind(), error.location()), (kind, location));
            assert!(error.parse_error().is_none());
            let end = location.map(|location| format!(" at {location}"));
            assert_eq!(error.to_string().contains(end.as_deref().unwrap_or(" at line")), end.is_some());
            assert!(!format!("{error:#}").contains("line"));
        }
    }

    #[test]
    fn no_message_grows_with_a_key_or_a_number() {
        let length = if cfg!(miri) { 1_000 } else { 100_000 };
        let (key, number) = ("k".repeat(length), "9".repeat(length));
        let document = Document::parse(format!("{{\"{key}\":{number},\"{key}\":0}}")).unwrap();
        let (_, number) = document.root().as_object().unwrap().iter().next().unwrap();
        let errors = [
            Error::from(ParseOptions::new().reject_duplicate_keys().parse_value(document.source()).unwrap_err()),
            document.root().get_required(&key).unwrap_err().into(),
            document.root().get_required(&format!("{key}k")).unwrap_err().into(),
            u8::try_from(number).unwrap_err().into(),
            f64::try_from(number).unwrap_err().into(),
            canonical::to_string(&document).unwrap_err().into(),
            canonical::to_string(number).unwrap_err().into(),
            #[cfg(feature = "serde")]
            from_value::<f64>(number).unwrap_err(),
        ];
        for error in errors {
            assert!(error.to_string().len() < 300, "{error}");
        }
    }
}
