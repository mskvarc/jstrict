//! The message of an error without anything from the JSON it's about.
//!
//! Each error writes this message itself, because only it knows which of its words come from the JSON.

use crate::{canonical::error::CanonicalError, error::Error, parse::ParseError, shape_error::ShapeError};
use core::fmt;

/// The message of an error without any text of the JSON, for a log or for an answer to a stranger.
///
/// You get it from `redacted` on an error. It says what's wrong and where, as the error does. It leaves out the keys,
/// numbers, characters and words that the error quotes. It also leaves out a message that your own code or one of your
/// types wrote, because nobody but you knows what's in it. `Display` ends with the location, and `{:#}` leaves that
/// out.
///
/// What your program asked for stays, such as a missing key, a field of a struct or a kind of value. So does a JSON
/// Pointer, or the step of it that leads nowhere. If you pass a key or a pointer that comes from the JSON, such as the
/// `path` of a JSON Patch, it's in the message too.
///
/// ```
/// use jstrict::{Document, ParseOptions};
///
/// let strict = ParseOptions::new().reject_duplicate_keys();
/// if let Err(error) = strict.parse_document(r#"{"secret": 1, "secret": 2}"#) {
///     assert_eq!(
///         error.redacted().to_string(),
///         "duplicate key at line 1, column 15, first at line 1, column 2"
///     );
/// }
/// let doc = Document::parse(r#"{"pin": 123456}"#)?;
/// if let Err(error) = doc.read_required::<u16>("pin") {
///     assert_eq!(
///         format!("{:#}", error.redacted()),
///         "expected a number that fits u16, found another number"
///     );
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct Redacted<'a> {
    /// The error.
    error: Held<'a>,
}

/// The error whose message it is.
#[derive(Clone, Copy)]
enum Held<'a> {
    /// An error about a text.
    Parse(&'a ParseError),
    /// An error about the shape of a value.
    Shape(&'a ShapeError),
    /// An error of the canonical form.
    Canonical(&'a CanonicalError),
    /// Any of them, or one that came through serde.
    Any(&'a Error),
}

impl fmt::Display for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.error {
            Held::Parse(error) => error.write_redacted(f),
            Held::Shape(error) => error.write_redacted(f),
            Held::Canonical(error) => error.write_redacted(f),
            Held::Any(error) => error.write_redacted(f),
        }
    }
}

/// Writes the message in quotes. It has nothing of the JSON either.
impl fmt::Debug for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Redacted(\"{self}\")")
    }
}

/// Defines `redacted` for an error.
macro_rules! redacted {
    ($($(#[$doc:meta])* $error:ident is $held:ident;)*) => {$(
        impl $error {
            $(#[$doc])*
            #[must_use]
            pub fn redacted(&self) -> Redacted<'_> {
                Redacted { error: Held::$held(self) }
            }
        }
    )*};
}

redacted! {
    /// Returns the message of this error without any text of the JSON, for a log or for an answer to a stranger.
    ///
    /// The message of the error itself never shows a string, but it can show a key, a character, or a word that stands
    /// where a value should. This one shows none of them. [`Redacted`] explains what it leaves out.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// if let Err(error) = Document::parse("{\"id\": X7}") {
    ///     assert_eq!(
    ///         error.redacted().to_string(),
    ///         "expected a value after ':', found another character at line 1, column 8"
    ///     );
    /// }
    /// ```
    ParseError is Parse;

    /// Returns the message of this error without any text of the JSON, for a log or for an answer to a stranger.
    ///
    /// The key or the pointer you asked for stays, so don't pass one from the JSON if it must not be shown. A duplicate
    /// key, a number that doesn't fit and the message of [`custom`](ShapeError::custom) go. [`Redacted`] explains what
    /// it leaves out.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"pin": 123456}"#)?;
    /// if let Err(error) = doc.read_required::<u16>("pin") {
    ///     assert_eq!(
    ///         error.redacted().to_string(),
    ///         "expected a number that fits u16, found another number at line 1, column 9"
    ///     );
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ShapeError is Shape;

    /// Returns the message of this error without any text of the JSON, for a log or for an answer to a stranger.
    ///
    /// ```
    /// use jstrict::{Value, canonical};
    ///
    /// if let Err(error) = canonical::to_string(&Value::parse("[1e999]")?) {
    ///     assert_eq!(
    ///         error.redacted().to_string(),
    ///         "a number is out of the range of a double"
    ///     );
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    CanonicalError is Canonical;

    /// Returns the message of this error without any text of the JSON, for a log or for an answer to a stranger.
    ///
    /// If the error came from one of your types through serde, the names of its fields and variants stay, and a message
    /// that the type wrote itself goes. [`Redacted`] explains what it leaves out.
    ///
    /// ```
    /// use jstrict::{Error, Value};
    ///
    /// let error = Error::from(Value::parse("[1 2]").unwrap_err());
    /// assert_eq!(
    ///     error.redacted().to_string(),
    ///     "expected ',' or ']', found another character at line 1, column 4"
    /// );
    /// ```
    Error is Any;
}

#[cfg(test)]
mod tests {
    use crate::document::Document;
    use alloc::format;

    #[test]
    fn debug_shows_the_message() {
        let error = Document::parse("[1,x]").unwrap_err();
        let expected = r#"Redacted("expected a value after ',', found another character at line 1, column 4")"#;
        assert_eq!(format!("{:?}", error.redacted()), expected);
    }
}
