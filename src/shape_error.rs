//! The error for JSON that has a different shape than the reader expects.
//!
//! [`ShapeError::custom`] is in `value_ref::conversion`, because it takes a [`ValueRef`](crate::ValueRef).

use crate::{
    kind::Kind,
    location::Location,
    message::{LoneNumber, ShownKey, ShownText, write_debug, write_location},
    number::{Number, NumberBuf},
};
use alloc::{borrow::ToOwned, boxed::Box};
use core::{convert::Infallible, error, fmt};

/// The JSON doesn't have the shape you asked for.
///
/// You get it from the lookups by key, from [`pointer`](crate::ValueRef::pointer), from the `TryFrom` conversions of a
/// [`ValueRef`](crate::ValueRef) or a `&Value`,
/// and from [`read_required`](crate::ValueRef::read_required) and [`read_optional`](crate::ValueRef::read_optional),
/// which do both. If you have a rule of your own to enforce, create one with [`custom`](ShapeError::custom). It
/// converts into [`Error`](crate::Error), as a [`ParseError`](crate::ParseError) does.
///
/// If the value is part of a [`Document`](crate::Document), the message ends with its location, and `{error:#}` leaves
/// that out. An error about a [`Value`](crate::Value) has no location, so parse into a document if a person is going to
/// read the errors.
///
/// ```
/// use jstrict::{Document, ShapeErrorKind};
///
/// let doc = Document::parse("{\n  \"port\": \"80\"\n}")?;
/// if let Err(error) = doc.read_required::<u16>("port") {
///     assert_eq!(error.kind(), ShapeErrorKind::WrongKind);
///     assert_eq!(
///         error.to_string(),
///         "expected a number, found a string at line 2, column 11"
///     );
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct ShapeError {
    /// What's wrong and where. The box keeps a `Result` small.
    details: Box<Details>,
}

/// What a [`ShapeError`] knows.
#[derive(Clone, PartialEq, Eq)]
struct Details {
    /// What's wrong.
    detail: Detail,
    /// The location of the value in a document, or that of the key for a duplicate.
    location: Option<Location>,
}

/// What's wrong, with whatever the message needs.
#[derive(Clone, PartialEq, Eq)]
enum Detail {
    /// The object has no member with this key.
    MissingKey {
        /// The key.
        key: Box<str>,
    },
    /// The object has several members with this key.
    DuplicateKey {
        /// The key.
        key: Box<str>,
        /// The location of the first one in a document.
        first: Option<Location>,
    },
    /// The value is of another kind.
    WrongKind {
        /// The kind the caller asked for.
        expected: Kind,
        /// The kind the value has.
        found: Kind,
    },
    /// The value is a number that doesn't fit the Rust type.
    UnrepresentableNumber {
        /// The number.
        number: NumberBuf,
        /// The name of the type.
        target: &'static str,
    },
    /// The value breaks a rule of the caller.
    Custom {
        /// What the caller says about it.
        message: Box<str>,
    },
    /// The array has no item that this step of a JSON Pointer names.
    MissingItem {
        /// The step.
        step: Box<str>,
    },
    /// The text that a caller passed as a JSON Pointer isn't one.
    InvalidPointer {
        /// The text.
        pointer: Box<str>,
    },
}

/// What a [`ShapeError`] is about.
///
/// ```
/// use jstrict::{ShapeErrorKind, json};
///
/// let person = json!({"name": "Ada"});
/// let missing = person.get_required("born").map_err(|error| error.kind());
/// assert_eq!(missing, Err(ShapeErrorKind::MissingKey));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShapeErrorKind {
    /// The object has no member with the key you need.
    MissingKey,
    /// The object has more than one member with the key, so there's no single answer.
    DuplicateKey,
    /// The value is of another kind, such as a string where you asked for a number.
    WrongKind,
    /// The value is a number that doesn't fit the type, such as `300` or `1.5` for a `u8`, or `1e400` for an `f64`.
    UnrepresentableNumber,
    /// The value breaks a rule of your own, and your code made the error with
    /// [`ShapeError::custom`](crate::ShapeError::custom).
    Custom,
    /// The array has no item at the index that a JSON Pointer names.
    MissingItem,
    /// The text you passed as a JSON Pointer isn't one. It has to be empty or start with a slash, and `~` can only stand
    /// in `~0` and `~1` (RFC 6901 section 3).
    InvalidPointer,
}

impl ShapeError {
    /// The error about `detail` at `location`.
    fn new(detail: Detail, location: Option<Location>) -> ShapeError {
        ShapeError {
            details: Box::new(Details { detail, location }),
        }
    }

    /// The object at `location` has no member `key`.
    pub(crate) fn missing_key(key: &str, location: Option<Location>) -> ShapeError {
        ShapeError::new(Detail::MissingKey { key: key.into() }, location)
    }

    /// The key `key` at `location` already occurred at `first`.
    pub(crate) fn duplicate_key(key: &str, first: Option<Location>, location: Option<Location>) -> ShapeError {
        ShapeError::new(Detail::DuplicateKey { key: key.into(), first }, location)
    }

    /// The value at `location` is of the kind `found` instead of `expected`.
    pub(crate) fn wrong_kind(expected: Kind, found: Kind, location: Option<Location>) -> ShapeError {
        ShapeError::new(Detail::WrongKind { expected, found }, location)
    }

    /// The number at `location` doesn't fit the Rust type named `target`.
    pub(crate) fn unrepresentable_number(number: &Number, target: &'static str, location: Option<Location>) -> ShapeError {
        let number = number.to_owned();
        ShapeError::new(Detail::UnrepresentableNumber { number, target }, location)
    }

    /// The value at `location` breaks a rule of the caller, which `message` explains.
    pub(crate) fn broken_rule(message: Box<str>, location: Option<Location>) -> ShapeError {
        ShapeError::new(Detail::Custom { message }, location)
    }

    /// The array at `location` has no item that the step `step` of a JSON Pointer names.
    pub(crate) fn missing_item(step: &str, location: Option<Location>) -> ShapeError {
        ShapeError::new(Detail::MissingItem { step: step.into() }, location)
    }

    /// The text `pointer` isn't a JSON Pointer.
    pub(crate) fn invalid_pointer(pointer: &str) -> ShapeError {
        ShapeError::new(Detail::InvalidPointer { pointer: pointer.into() }, None)
    }

    /// Returns what the error is about.
    ///
    /// ```
    /// use jstrict::{ShapeErrorKind, json};
    ///
    /// if let Err(error) = u8::try_from(&json!(300)) {
    ///     assert_eq!(error.kind(), ShapeErrorKind::UnrepresentableNumber);
    /// }
    /// ```
    #[must_use]
    pub fn kind(&self) -> ShapeErrorKind {
        match self.details.detail {
            Detail::MissingKey { .. } => ShapeErrorKind::MissingKey,
            Detail::DuplicateKey { .. } => ShapeErrorKind::DuplicateKey,
            Detail::WrongKind { .. } => ShapeErrorKind::WrongKind,
            Detail::UnrepresentableNumber { .. } => ShapeErrorKind::UnrepresentableNumber,
            Detail::Custom { .. } => ShapeErrorKind::Custom,
            Detail::MissingItem { .. } => ShapeErrorKind::MissingItem,
            Detail::InvalidPointer { .. } => ShapeErrorKind::InvalidPointer,
        }
    }

    /// Returns the location in the source, or `None` if the value isn't part of a [`Document`](crate::Document).
    ///
    /// For a missing key it's the location of the object, for a missing item that of the array, and for a duplicate key
    /// that of the second one.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"id": 7, "id": 8}"#)?;
    /// if let Err(error) = doc.root().get_optional("id") {
    ///     assert_eq!(error.location().map(|at| at.column()), Some(11));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[doc(alias = "line")]
    #[doc(alias = "column")]
    #[must_use]
    pub fn location(&self) -> Option<Location> {
        self.details.location
    }

    /// Returns where a duplicate key occurs first, if the object is part of a [`Document`](crate::Document).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"id": 7, "id": 8}"#)?;
    /// if let Err(error) = doc.root().get_optional("id") {
    ///     assert_eq!(error.first_key_location().map(|at| at.column()), Some(2));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn first_key_location(&self) -> Option<Location> {
        match self.details.detail {
            Detail::DuplicateKey { first, .. } => first,
            Detail::MissingKey { .. }
            | Detail::WrongKind { .. }
            | Detail::UnrepresentableNumber { .. }
            | Detail::Custom { .. }
            | Detail::MissingItem { .. }
            | Detail::InvalidPointer { .. } => None,
        }
    }

    /// Returns the key, for a missing key or a duplicate key.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// if let Err(error) = json!({}).get_required("id") {
    ///     assert_eq!(error.key(), Some("id"));
    /// }
    /// ```
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        match &self.details.detail {
            Detail::MissingKey { key } | Detail::DuplicateKey { key, .. } => Some(key),
            Detail::WrongKind { .. }
            | Detail::UnrepresentableNumber { .. }
            | Detail::Custom { .. }
            | Detail::MissingItem { .. }
            | Detail::InvalidPointer { .. } => None,
        }
    }

    /// Returns the kind you asked for, if the value is of another one.
    ///
    /// ```
    /// use jstrict::{Kind, json};
    ///
    /// if let Err(error) = bool::try_from(&json!("yes")) {
    ///     assert_eq!(error.expected(), Some(Kind::Bool));
    /// }
    /// ```
    #[must_use]
    pub fn expected(&self) -> Option<Kind> {
        match self.details.detail {
            Detail::WrongKind { expected, .. } => Some(expected),
            Detail::MissingKey { .. }
            | Detail::DuplicateKey { .. }
            | Detail::UnrepresentableNumber { .. }
            | Detail::Custom { .. }
            | Detail::MissingItem { .. }
            | Detail::InvalidPointer { .. } => None,
        }
    }

    /// Returns the kind of the value, if you asked for another one.
    ///
    /// ```
    /// use jstrict::{Kind, json};
    ///
    /// if let Err(error) = bool::try_from(&json!("yes")) {
    ///     assert_eq!(error.found(), Some(Kind::String));
    /// }
    /// ```
    #[must_use]
    pub fn found(&self) -> Option<Kind> {
        match self.details.detail {
            Detail::WrongKind { found, .. } => Some(found),
            Detail::MissingKey { .. }
            | Detail::DuplicateKey { .. }
            | Detail::UnrepresentableNumber { .. }
            | Detail::Custom { .. }
            | Detail::MissingItem { .. }
            | Detail::InvalidPointer { .. } => None,
        }
    }

    /// Returns the number that doesn't fit the type.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// if let Err(error) = u8::try_from(&json!(300)) {
    ///     assert_eq!(error.number().map(|number| number.as_str()), Some("300"));
    /// }
    /// ```
    #[must_use]
    pub fn number(&self) -> Option<&Number> {
        match &self.details.detail {
            Detail::UnrepresentableNumber { number, .. } => Some(number),
            Detail::MissingKey { .. }
            | Detail::DuplicateKey { .. }
            | Detail::WrongKind { .. }
            | Detail::Custom { .. }
            | Detail::MissingItem { .. }
            | Detail::InvalidPointer { .. } => None,
        }
    }

    /// Returns the step of a JSON Pointer that names no item of the array, as it stands in the pointer.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// if let Err(error) = json!({"tags": ["new"]}).pointer("/tags/1") {
    ///     assert_eq!(error.step(), Some("1"));
    /// }
    /// ```
    #[must_use]
    pub fn step(&self) -> Option<&str> {
        match &self.details.detail {
            Detail::MissingItem { step } => Some(step),
            Detail::MissingKey { .. }
            | Detail::DuplicateKey { .. }
            | Detail::WrongKind { .. }
            | Detail::UnrepresentableNumber { .. }
            | Detail::Custom { .. }
            | Detail::InvalidPointer { .. } => None,
        }
    }
}

/// Never happens. `try_into()?` into a [`Value`](crate::Value) can't fail, and this lets you use it next to conversions
/// that can.
impl From<Infallible> for ShapeError {
    fn from(never: Infallible) -> ShapeError {
        match never {}
    }
}

impl ShapeError {
    /// Writes the message of [`redacted`](ShapeError::redacted).
    ///
    /// A missing key is a word of the caller and not of the JSON, so it stays, and so do the steps of a JSON Pointer.
    pub(crate) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.details.detail {
            Detail::DuplicateKey { .. } => f.write_str("duplicate key")?,
            Detail::UnrepresentableNumber { target, .. } => write!(f, "expected a number that fits {target}, found another number")?,
            Detail::Custom { .. } => f.write_str("a value that the program does not accept")?,
            Detail::MissingKey { .. } | Detail::WrongKind { .. } | Detail::MissingItem { .. } | Detail::InvalidPointer { .. } => {
                return fmt::Display::fmt(self, f);
            }
        }
        write_location(f, self.location(), self.first_key_location())
    }
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.details.detail {
            Detail::MissingKey { key } if self.details.location.is_some() && !f.alternate() => {
                write!(f, "missing key {} in the object", ShownKey(key))?;
            }
            Detail::MissingKey { key } => write!(f, "missing key {}", ShownKey(key))?,
            Detail::DuplicateKey { key, .. } => write!(f, "duplicate key {}", ShownKey(key))?,
            Detail::WrongKind { expected, found } => {
                let (expected, found) = (expected.with_article(), found.with_article());
                write!(f, "expected {expected}, found {found}")?;
            }
            Detail::UnrepresentableNumber { number, target } => {
                write!(f, "expected a number that fits {target}, found {}", LoneNumber(number.as_str()))?;
            }
            Detail::Custom { message } => f.write_str(message)?,
            Detail::MissingItem { step } if self.details.location.is_some() && !f.alternate() => {
                write!(f, "missing item {} in the array", ShownKey(step))?;
            }
            Detail::MissingItem { step } => write!(f, "missing item {}", ShownKey(step))?,
            Detail::InvalidPointer { pointer } => {
                let needs = if pointer.starts_with('/') {
                    "a 0 or a 1 behind each ~"
                } else {
                    "a slash in front"
                };
                write!(f, "a JSON Pointer needs {needs}, and this one is {}", ShownText(pointer))?;
            }
        }
        write_location(f, self.location(), self.first_key_location())
    }
}

impl fmt::Debug for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_debug(f, self.kind(), self)
    }
}

impl error::Error for ShapeError {}

#[cfg(test)]
mod tests {
    use crate::{
        kind::Kind,
        location::Location,
        number::{Number, NumberBuf},
        shape_error::{ShapeError, ShapeErrorKind},
        span::Span,
    };
    use alloc::{format, string::ToString};

    #[test]
    fn a_wrong_kind_names_both_kinds() {
        let error = ShapeError::wrong_kind(Kind::Array, Kind::Null, None);
        assert_eq!(error.kind(), ShapeErrorKind::WrongKind);
        assert_eq!((error.expected(), error.found()), (Some(Kind::Array), Some(Kind::Null)));
        assert_eq!(error.to_string(), "expected an array, found null");
        assert_eq!(format!("{error:?}"), "WrongKind(\"expected an array, found null\")");
    }

    #[test]
    fn a_duplicate_key_names_both_locations() {
        let source = "{\n\"a\":1,\n \"a\":2}";
        let first = Location::new(source, Span::new(2, 5));
        let second = Location::new(source, Span::new(10, 13));
        let error = ShapeError::duplicate_key("a", Some(first), Some(second));
        assert_eq!(error.kind(), ShapeErrorKind::DuplicateKey);
        assert_eq!((error.first_key_location(), error.location()), (Some(first), Some(second)));
        assert_eq!(error.to_string(), "duplicate key \"a\" at line 3, column 2, first at line 2, column 1");
        assert_eq!(format!("{error:#}"), "duplicate key \"a\"");
    }

    #[test]
    fn a_missing_key_is_named_with_or_without_a_location() {
        let error = ShapeError::missing_key("id", None);
        assert_eq!((error.kind(), error.key()), (ShapeErrorKind::MissingKey, Some("id")));
        assert_eq!(error.to_string(), "missing key \"id\"");
        let located = ShapeError::missing_key("id", Some(Location::new("{}", Span::new(0, 2))));
        assert_eq!(located.to_string(), "missing key \"id\" in the object at line 1, column 1");
        assert_eq!(format!("{located:#}"), "missing key \"id\"");
    }

    #[test]
    fn a_number_that_does_not_fit_is_named_with_the_type() {
        let error = ShapeError::unrepresentable_number(&NumberBuf::from(300), "u8", None);
        assert_eq!(error.kind(), ShapeErrorKind::UnrepresentableNumber);
        assert_eq!(error.number().map(Number::as_str), Some("300"));
        assert_eq!(error.to_string(), "expected a number that fits u8, found 300");
    }
}
