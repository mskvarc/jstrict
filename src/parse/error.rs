//! What's wrong with a text, and where. `detail` holds what an error knows about it, and `message` turns that into
//! words.

mod detail;
mod message;
#[cfg(test)]
mod tests;

use crate::{
    kind::Container,
    location::Location,
    message::{write_debug, write_location},
    parse::{error::detail::Detail, fault::Fault, limits::Limits},
    span::Span,
};
use alloc::boxed::Box;
use core::{error, fmt};

/// The text isn't JSON, or one of your options refuses it.
///
/// It reports the first fault in reading order. `Display` says what was expected, what the text has instead, and where.
/// `{error:#}` leaves the location out, and for a duplicate key the location of the first one too.
/// [`location`](ParseError::location) returns the line, the column and the bytes. Any release can change the wording of
/// the message, but not the kind or the location. It converts into [`Error`](crate::Error), which covers the other
/// errors of the crate too.
///
/// ```
/// use jstrict::{ParseErrorKind, Value};
///
/// if let Err(error) = Value::parse("{\n  \"port\": 80,\n}") {
///     assert_eq!(error.kind(), ParseErrorKind::UnexpectedCharacter);
///     assert_eq!(error.unexpected(), Some('}'));
///     assert_eq!(error.location().line(), 3);
///     assert_eq!(
///         format!("config.json: {error}"),
///         "config.json: expected a key in double quotes after ',', found '}' at line 3, column 1"
///     );
/// }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct ParseError {
    /// What's wrong and where. The box keeps a `Result` small.
    details: Box<Details>,
}

/// What a [`ParseError`] knows.
#[derive(Clone, PartialEq, Eq)]
struct Details {
    /// What's wrong.
    detail: Detail,
    /// Where.
    location: Location,
}

/// What a [`ParseError`] is about.
///
/// ```
/// use jstrict::{ParseErrorKind, Value};
///
/// let kind = |text: &str| Value::parse(text).map_err(|error| error.kind()).err();
/// assert_eq!(kind("[1, 2"), Some(ParseErrorKind::UnexpectedEnd));
/// assert_eq!(kind("[1, 2}"), Some(ParseErrorKind::UnexpectedCharacter));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The text ends before the value does. An empty text counts too.
    UnexpectedEnd,
    /// There's a character that the grammar doesn't allow there, such as a comma before a closing bracket, a digit
    /// after a leading zero, a control character in a string, or a byte order mark (RFC 8259 sections 2 to 8.1).
    /// [`unexpected`](ParseError::unexpected) returns the character.
    UnexpectedCharacter,
    /// The bytes aren't UTF-8 (RFC 8259 section 8.1).
    InvalidUtf8,
    /// A backslash in a string doesn't start one of the escapes of RFC 8259 section 7.
    InvalidEscape,
    /// A `\u` escape names one half of a surrogate pair, and the other half isn't next to it. No Unicode character has
    /// such an escape (RFC 8259 section 8.2).
    LoneSurrogate,
    /// An object has two members with the same key, and
    /// [`ParseOptions::reject_duplicate_keys`](crate::ParseOptions::reject_duplicate_keys) is set.
    DuplicateKey,
    /// The text is nested deeper than [`ParseOptions::max_depth`](crate::ParseOptions::max_depth) allows.
    DepthLimit,
    /// The text has more than `u32::MAX` bytes, or there isn't enough memory for a copy of the text, for its values and
    /// keys, or for looking up the keys of a large object. On a 32-bit target, that can happen from a few hundred
    /// megabytes of text on.
    InputTooLarge,
    /// The text has more values than [`ParseOptions::max_values`](crate::ParseOptions::max_values) allows.
    ValueLimit,
}

impl ParseError {
    /// The error for the text `bytes`, which the parser refuses because of `fault`.
    pub(super) fn of_fault(fault: Fault, bytes: &[u8], limits: Limits) -> ParseError {
        let (before, rest) = bytes.split_at_checked(fault.offset).unwrap_or((bytes, &[]));
        // The parser has read the text up to the fault, so that part is UTF-8.
        let before = str::from_utf8(before).unwrap_or_default();
        let (detail, length) = Detail::of(fault, before, rest, limits);
        let span = Span::new(fault.offset, fault.offset + length);
        ParseError::new(detail, Location::new(before, span))
    }

    /// The error for a text with the key `key` at `first` and again, in the same object, at `second`.
    pub(super) fn duplicate_key(key: Box<str>, first: Location, second: Location) -> ParseError {
        ParseError::new(Detail::DuplicateKey { key, first }, second)
    }

    /// This error, with `innermost` as the container in which a text ends too early, and where that container starts.
    /// An error of another kind doesn't change.
    pub(super) fn inside(mut self, innermost: (Container, Location)) -> ParseError {
        if let Detail::UnexpectedEnd { container, .. } = &mut self.details.detail {
            *container = Some(innermost);
        }
        self
    }

    /// The error with this detail and location.
    fn new(detail: Detail, location: Location) -> ParseError {
        ParseError {
            details: Box::new(Details { detail, location }),
        }
    }

    /// Returns what the error is about.
    ///
    /// ```
    /// use jstrict::{ParseErrorKind, Value};
    ///
    /// if let Err(error) = Value::parse("") {
    ///     assert_eq!(error.kind(), ParseErrorKind::UnexpectedEnd);
    /// }
    /// ```
    #[must_use]
    pub fn kind(&self) -> ParseErrorKind {
        self.details.detail.kind()
    }

    /// Returns the location of the fault.
    ///
    /// The line and column are those of the first byte of the span. The span covers:
    ///
    /// | Kind | Bytes |
    /// | --- | --- |
    /// | [`UnexpectedEnd`](ParseErrorKind::UnexpectedEnd) | none, at the end of the text |
    /// | [`UnexpectedCharacter`](ParseErrorKind::UnexpectedCharacter) | the character |
    /// | [`InvalidUtf8`](ParseErrorKind::InvalidUtf8) | the bytes that don't form a character |
    /// | [`InvalidEscape`](ParseErrorKind::InvalidEscape) | the escape, up to and including the character that's wrong |
    /// | [`LoneSurrogate`](ParseErrorKind::LoneSurrogate) | the escape of the half that stands alone |
    /// | [`DuplicateKey`](ParseErrorKind::DuplicateKey) | the second key with its quotes |
    /// | [`DepthLimit`](ParseErrorKind::DepthLimit) | the bracket that opens one level too many |
    /// | [`ValueLimit`](ParseErrorKind::ValueLimit) | the first character of the value that's one too many |
    /// | [`InputTooLarge`](ParseErrorKind::InputTooLarge) | none, where the text passes the limit or the memory runs out |
    ///
    /// ```
    /// use jstrict::Value;
    ///
    /// if let Err(error) = Value::parse("[1, 2 3]") {
    ///     let at = error.location();
    ///     assert_eq!((at.line(), at.column(), at.span().start()), (1, 7, 6));
    /// }
    /// ```
    #[doc(alias = "line")]
    #[doc(alias = "column")]
    #[must_use]
    pub fn location(&self) -> Location {
        self.details.location
    }

    /// Returns the character that isn't allowed there, for an unexpected character.
    ///
    /// ```
    /// use jstrict::Value;
    ///
    /// if let Err(error) = Value::parse("['a']") {
    ///     assert_eq!(error.unexpected(), Some('\''));
    /// }
    /// ```
    #[must_use]
    pub fn unexpected(&self) -> Option<char> {
        match self.details.detail {
            Detail::UnexpectedCharacter { found, .. } => Some(found),
            Detail::UnexpectedEnd { .. }
            | Detail::InvalidUtf8 { .. }
            | Detail::InvalidEscape { .. }
            | Detail::LoneSurrogate { .. }
            | Detail::DuplicateKey { .. }
            | Detail::DepthLimit { .. }
            | Detail::ValueLimit { .. }
            | Detail::InputTooLarge { .. }
            | Detail::NoMemory => None,
        }
    }

    /// Returns the key that occurs twice, for a duplicate key.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// if let Err(error) = ParseOptions::new()
    ///     .reject_duplicate_keys()
    ///     .parse_value(r#"{"a": 1, "a": 2}"#)
    /// {
    ///     assert_eq!(error.key(), Some("a"));
    /// }
    /// ```
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        self.duplicate().map(|(key, _)| key)
    }

    /// Returns where the key occurs first, for a duplicate key.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// if let Err(error) = ParseOptions::new()
    ///     .reject_duplicate_keys()
    ///     .parse_value(r#"{"a": 1, "a": 2}"#)
    /// {
    ///     assert_eq!(error.first_key_location().map(|at| at.column()), Some(2));
    ///     assert_eq!(error.location().column(), 10);
    /// }
    /// ```
    #[must_use]
    pub fn first_key_location(&self) -> Option<Location> {
        self.duplicate().map(|(_, first)| first)
    }

    /// The key that occurs twice, and where it occurs first.
    fn duplicate(&self) -> Option<(&str, Location)> {
        match &self.details.detail {
            Detail::DuplicateKey { key, first } => Some((key, *first)),
            Detail::UnexpectedEnd { .. }
            | Detail::UnexpectedCharacter { .. }
            | Detail::InvalidUtf8 { .. }
            | Detail::InvalidEscape { .. }
            | Detail::LoneSurrogate { .. }
            | Detail::DepthLimit { .. }
            | Detail::ValueLimit { .. }
            | Detail::InputTooLarge { .. }
            | Detail::NoMemory => None,
        }
    }
}

impl ParseError {
    /// Writes the message of [`redacted`](ParseError::redacted).
    pub(crate) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.details.detail.write_redacted(f)?;
        self.write_locations(f)
    }

    /// Ends a message with the locations that the error has. `{:#}` writes none of them.
    fn write_locations(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_location(f, Some(self.location()), self.first_key_location())?;
        if let Detail::UnexpectedEnd {
            container: Some((container, start)),
            ..
        } = &self.details.detail
            && !f.alternate()
        {
            write!(f, ", in {container} that starts at {start}", container = container.kind().with_article())?;
        }
        Ok(())
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.details.detail, f)?;
        self.write_locations(f)
    }
}

impl fmt::Debug for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_debug(f, self.kind(), self)
    }
}

impl error::Error for ParseError {}
