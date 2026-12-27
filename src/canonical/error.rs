//! Why a value has no canonical text.

use crate::{
    location::Location,
    message::{ShownKey, ShownNumber, write_debug, write_location},
    number::{Number, NumberBuf},
};
use alloc::boxed::Box;
use core::{error, fmt};

/// The value has no canonical text in RFC 8785.
///
/// If the value is part of a [`Document`](crate::Document), the message ends with the location, and `{error:#}` leaves
/// it out. It converts into [`jstrict::Error`](crate::Error).
///
/// ```
/// use jstrict::{Document, canonical};
///
/// let doc = Document::parse("[\n  1e400\n]")?;
/// if let Err(error) = canonical::to_string(&doc) {
///     assert_eq!(
///         error.to_string(),
///         "the number 1e400 is out of the range of a double at line 2, column 3"
///     );
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct CanonicalError {
    /// What's wrong and where. The box keeps a `Result` small.
    details: Box<Details>,
}

/// What a [`CanonicalError`] knows.
#[derive(Clone, PartialEq, Eq)]
struct Details {
    /// What's wrong.
    detail: Detail,
    /// The location of the number or of the second key in a document.
    location: Option<Location>,
}

/// What's wrong, with whatever the message needs.
#[derive(Clone, PartialEq, Eq)]
enum Detail {
    /// An object has several members with this key.
    DuplicateKey {
        /// The key.
        key: Box<str>,
        /// The location of the first one in a document.
        first: Option<Location>,
    },
    /// The number is past the range of a double.
    NumberOutOfRange {
        /// The number.
        number: NumberBuf,
    },
}

/// What a [`CanonicalError`] is about.
///
/// ```
/// use jstrict::{CanonicalErrorKind, Value, canonical};
///
/// let value = Value::parse(r#"{"a": 1, "a": 2}"#)?;
/// let kind = canonical::to_string(&value)
///     .map_err(|error| error.kind())
///     .err();
/// assert_eq!(kind, Some(CanonicalErrorKind::DuplicateKey));
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CanonicalErrorKind {
    /// An object has two members with the same key (RFC 8785 section 3.1).
    DuplicateKey,
    /// A number is past the range of a double (RFC 8785 section 3.2.2.3).
    NumberOutOfRange,
}

impl CanonicalError {
    /// The key `key` at `location` already occurred at `first`.
    pub(super) fn duplicate_key(key: &str, first: Option<Location>, location: Option<Location>) -> CanonicalError {
        let detail = Detail::DuplicateKey { key: key.into(), first };
        CanonicalError {
            details: Box::new(Details { detail, location }),
        }
    }

    /// The number `number` at `location` is past the range of a double.
    pub(super) fn number_out_of_range(number: NumberBuf, location: Option<Location>) -> CanonicalError {
        let detail = Detail::NumberOutOfRange { number };
        CanonicalError {
            details: Box::new(Details { detail, location }),
        }
    }

    /// Returns what the error is about.
    ///
    /// ```
    /// use jstrict::{CanonicalErrorKind, Value, canonical};
    ///
    /// if let Err(error) = canonical::to_string(&Value::parse("-1e999")?) {
    ///     assert_eq!(error.kind(), CanonicalErrorKind::NumberOutOfRange);
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn kind(&self) -> CanonicalErrorKind {
        match self.details.detail {
            Detail::DuplicateKey { .. } => CanonicalErrorKind::DuplicateKey,
            Detail::NumberOutOfRange { .. } => CanonicalErrorKind::NumberOutOfRange,
        }
    }

    /// Returns the location of the number or of the second key, or `None` if the value isn't part of a
    /// [`Document`](crate::Document).
    ///
    /// ```
    /// use jstrict::{Document, canonical};
    ///
    /// if let Err(error) = canonical::to_string(&Document::parse("[0, 1e999]")?) {
    ///     assert_eq!(error.location().map(|at| at.column()), Some(5));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[doc(alias = "line")]
    #[doc(alias = "column")]
    #[must_use]
    pub fn location(&self) -> Option<Location> {
        self.details.location
    }

    /// Returns where a duplicate key occurs first, if the value is part of a [`Document`](crate::Document).
    ///
    /// ```
    /// use jstrict::{Document, canonical};
    ///
    /// if let Err(error) = canonical::to_string(&Document::parse(r#"{"a": 1, "a": 2}"#)?) {
    ///     assert_eq!(error.first_key_location().map(|at| at.column()), Some(2));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn first_key_location(&self) -> Option<Location> {
        match self.details.detail {
            Detail::DuplicateKey { first, .. } => first,
            Detail::NumberOutOfRange { .. } => None,
        }
    }

    /// Returns the key that occurs twice, for a duplicate key.
    ///
    /// ```
    /// use jstrict::{Value, canonical};
    ///
    /// if let Err(error) = canonical::to_string(&Value::parse(r#"{"a": 1, "a": 2}"#)?) {
    ///     assert_eq!(error.key(), Some("a"));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        match &self.details.detail {
            Detail::DuplicateKey { key, .. } => Some(key),
            Detail::NumberOutOfRange { .. } => None,
        }
    }

    /// Returns the number that's past the range of a double.
    ///
    /// ```
    /// use jstrict::{Value, canonical};
    ///
    /// if let Err(error) = canonical::to_string(&Value::parse("1e999")?) {
    ///     assert_eq!(error.number().map(|number| number.as_str()), Some("1e999"));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn number(&self) -> Option<&Number> {
        match &self.details.detail {
            Detail::DuplicateKey { .. } => None,
            Detail::NumberOutOfRange { number } => Some(number),
        }
    }
}

impl CanonicalError {
    /// Writes the message of [`redacted`](CanonicalError::redacted).
    pub(crate) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match &self.details.detail {
            Detail::DuplicateKey { .. } => "duplicate key",
            Detail::NumberOutOfRange { .. } => "a number is out of the range of a double",
        })?;
        write_location(f, self.location(), self.first_key_location())
    }
}

impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.details.detail {
            Detail::DuplicateKey { key, .. } => write!(f, "duplicate key {}", ShownKey(key))?,
            Detail::NumberOutOfRange { number } => write!(f, "the number {} is out of the range of a double", ShownNumber(number.as_str()))?,
        }
        write_location(f, self.location(), self.first_key_location())
    }
}

impl fmt::Debug for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_debug(f, self.kind(), self)
    }
}

impl error::Error for CanonicalError {}

#[cfg(test)]
mod tests {
    use crate::{
        canonical::error::{CanonicalError, CanonicalErrorKind},
        location::Location,
        number::{Number, NumberBuf},
        span::Span,
    };
    use alloc::{format, string::ToString};

    #[test]
    fn each_kind_names_what_has_no_canonical_text() {
        let location = |start| Some(Location::new(r#"{"a":1,"a":2}"#, Span::new(start, start + 3)));
        let duplicate = CanonicalError::duplicate_key("a", location(1), location(7));
        assert_eq!((duplicate.kind(), duplicate.key()), (CanonicalErrorKind::DuplicateKey, Some("a")));
        assert_eq!(duplicate.to_string(), "duplicate key \"a\" at line 1, column 8, first at line 1, column 2");
        assert_eq!(format!("{duplicate:#}"), "duplicate key \"a\"");
        assert!(format!("{duplicate:?}").starts_with("DuplicateKey(\"duplicate key"));

        let number = CanonicalError::number_out_of_range(NumberBuf::from(1), None);
        assert_eq!(number.kind(), CanonicalErrorKind::NumberOutOfRange);
        assert_eq!(number.number().map(Number::as_str), Some("1"));
        assert!(number.key().is_none() && duplicate.number().is_none());
        assert_eq!(number.to_string(), "the number 1 is out of the range of a double");
    }
}
