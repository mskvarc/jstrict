//! Turns a text into a value or a document.
//!
//! `read` checks that the bytes are UTF-8 and passes a `padded` copy to `parser`, which reads it once through the
//! positions of `source`. The parser reports what it reads to a `build`, which writes the nodes of a document or makes
//! a value right away. `escape` decodes strings that contain an escape.
//!
//! A `fault` is what the core reports about a text that isn't JSON, along with what the grammar `expected` there, and
//! `error` is what the caller sees of it. `options` are what a caller can ask for, and they become the `limits` of a
//! parse. `build` stops at the limits for depth and for values, and `duplicates` finds the first duplicate key in the
//! nodes.
//!
//! `path` reads a text again to find the path to a location in it.
//!
//! A `RawValue` comes from the check of `read`. Its two unchecked constructors are here as well, because a build with
//! debug assertions runs that check for them.

mod build;
#[cfg(feature = "serde")]
mod cursor;
mod duplicates;
mod error;
mod escape;
mod expected;
mod fault;
mod faultless;
mod limits;
mod options;
mod padded;
mod parser;
mod path;
mod read;
mod reader;
mod source;
mod token;

pub use crate::parse::{
    error::{ParseError, ParseErrorKind},
    options::ParseOptions,
    reader::{Reader, Token},
};

#[cfg(feature = "serde")]
pub(crate) use crate::parse::{
    cursor::{Next, TextCursor, read_str, read_text},
    token::Literal,
};

use crate::{document::Document, parse::limits::Limits, raw_value::RawValue, value::Value};
use alloc::{alloc::handle_alloc_error, borrow::Cow, boxed::Box, string::String, vec::Vec};
use core::{alloc::Layout, str::FromStr};

/// The whitespace of RFC 8259 section 2.
const WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

impl Value {
    /// Parses a JSON text into a value that you can change.
    ///
    /// The text can be a `&str`, a `String`, a `&[u8]` or anything else that has bytes. It has to hold exactly one
    /// value of any kind, with optional whitespace around it. Use [`ParseOptions`] to refuse duplicate keys, deep
    /// nesting and too many values.
    ///
    /// ```
    /// use jstrict::Value;
    ///
    /// let point = Value::parse(r#"{"x": 1, "y": 2.50}"#)?;
    /// assert_eq!(point.to_string(), r#"{"x":1,"y":2.50}"#);
    /// assert!(Value::parse(b"[1,]").is_err());
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first thing in the text that [`ParseOptions`] doesn't accept, with its location. You get
    /// [`InputTooLarge`](ParseErrorKind::InputTooLarge) for a text over `u32::MAX` bytes, or one that doesn't fit into
    /// memory.
    pub fn parse(text: impl AsRef<[u8]>) -> Result<Value, ParseError> {
        ParseOptions::new().parse_value(text)
    }
}

impl Document {
    /// Parses a JSON text into a document, which keeps a copy of the text.
    ///
    /// The text can be a `&str`, a `String`, a `&[u8]` or anything else that has bytes, up to `u32::MAX` of them. It
    /// has to hold exactly one value of any kind, with optional whitespace around it. Use [`ParseOptions`] to refuse
    /// duplicate keys, deep nesting and too many values.
    ///
    /// If you have a `Vec<u8>` or a `String` that you don't need afterwards, pass it to
    /// [`parse_owned`](Document::parse_owned), which keeps its buffer.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"["a", "b"]"#)?;
    /// assert_eq!(doc.root().as_array().map(|items| items.len()), Some(2));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first thing in the text that [`ParseOptions`] doesn't accept, with its location. You get
    /// [`InputTooLarge`](ParseErrorKind::InputTooLarge) for a text over `u32::MAX` bytes, or one that doesn't fit into
    /// memory.
    pub fn parse(text: impl AsRef<[u8]>) -> Result<Document, ParseError> {
        ParseOptions::new().parse_document(text)
    }

    /// Parses a JSON text into a document that keeps the buffer you pass in.
    ///
    /// The buffer can be a `Vec<u8>`, a `String` or anything else that converts into a `Vec<u8>`. If it has 64 bytes to
    /// spare, it stays where it is without another allocation. Otherwise it may move. The document keeps the buffer's
    /// whole capacity, so a short text in a large buffer holds on to that much memory. [`parse`](Document::parse) makes
    /// a copy of the right size instead.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let body: Vec<u8> = br#"{"id": 7}"#.to_vec();
    /// let doc = Document::parse_owned(body)?;
    /// assert_eq!(doc.source(), r#"{"id": 7}"#);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`Document::parse`]. The buffer is dropped in that case.
    pub fn parse_owned(text: impl Into<Vec<u8>>) -> Result<Document, ParseError> {
        ParseOptions::new().parse_document_owned(text)
    }
}

/// Returns the text of `string`, a JSON string that a parse has accepted, without its quotation marks and escapes. It
/// borrows from the string if there's no escape in it.
pub(crate) fn text_of_string(string: &str) -> Cow<'_, str> {
    let inside = string.get(1..string.len().saturating_sub(1)).unwrap_or_default();
    if inside.as_bytes().contains(&b'\\') {
        Cow::Owned(decoded(string))
    } else {
        Cow::Borrowed(inside)
    }
}

/// Decodes the escapes of `string`, a JSON string that a parse has accepted.
///
/// The string has been read before, so only memory can be missing. That ends the program here, as it does when a
/// `String` grows.
fn decoded(string: &str) -> String {
    match read::read_value(string.as_bytes(), Limits::NONE) {
        Ok(Value::String(text)) => text.into(),
        Ok(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)) | Err(_) => handle_alloc_error(Layout::for_value(string)),
    }
}

impl RawValue {
    /// Checks a JSON text and borrows the value in it, without the whitespace around it.
    ///
    /// It accepts the same texts as [`Value::parse`] and doesn't build anything. To check a long text, it makes a
    /// temporary copy. If you have a `String` that you don't need anymore, use `Box::<RawValue>::try_from`, which
    /// checks it in its own buffer. For bytes, such as the body of a request, use
    /// [`parse_bytes`](RawValue::parse_bytes).
    ///
    /// ```
    /// use jstrict::RawValue;
    ///
    /// let column = " {\"kind\" : \"roof\"}\n";
    /// let raw = RawValue::parse(column)?;
    /// assert_eq!(raw.as_str(), r#"{"kind" : "roof"}"#);
    /// assert!(RawValue::parse("{kind: roof}").is_err());
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`Value::parse`].
    #[doc(alias = "from_string")]
    pub fn parse(text: &str) -> Result<&RawValue, ParseError> {
        read::check_value(text).map(RawValue::from_text)
    }

    /// Checks the bytes of a JSON text and borrows the value in it, without the whitespace around it.
    ///
    /// It's [`parse`](RawValue::parse) for bytes that nobody has checked for UTF-8 yet. If they aren't UTF-8, that's an
    /// error.
    ///
    /// ```
    /// use jstrict::{ParseErrorKind, RawValue};
    ///
    /// let body: &[u8] = b"{\"kind\" : \"roof\"}\r\n";
    /// assert_eq!(
    ///     RawValue::parse_bytes(body)?.as_str(),
    ///     r#"{"kind" : "roof"}"#
    /// );
    ///
    /// let latin_1 = b"\"caf\xe9\"";
    /// let error = RawValue::parse_bytes(latin_1).map_err(|error| error.kind());
    /// assert_eq!(error.err(), Some(ParseErrorKind::InvalidUtf8));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`Value::parse`].
    #[doc(alias = "from_slice")]
    #[doc(alias = "from_utf8")]
    pub fn parse_bytes(bytes: &[u8]) -> Result<&RawValue, ParseError> {
        read::check_value_in_bytes(bytes).map(RawValue::from_text)
    }

    /// Borrows a text as a raw value without checking it.
    ///
    /// Use it for a text that was checked before and that nothing has changed since, such as one that you stored after
    /// [`parse`](RawValue::parse) accepted it. It costs nothing, where a check reads the whole text again. For an
    /// `Arc<RawValue>`, pass the result to `Arc::from`, which copies the text once.
    ///
    /// ```
    /// use jstrict::{ParseError, RawValue};
    ///
    /// /// The rows of a table, which only takes the text of a JSON value.
    /// struct Table {
    ///     rows: Vec<String>,
    /// }
    ///
    /// impl Table {
    ///     fn insert(&mut self, text: &str) -> Result<(), ParseError> {
    ///         self.rows.push(RawValue::parse(text)?.as_str().to_owned());
    ///         Ok(())
    ///     }
    ///
    ///     fn row(&self, index: usize) -> Option<&RawValue> {
    ///         let text = self.rows.get(index)?;
    ///         // SAFETY: `insert` is the only way into `rows`, and it stores the text of a value that was checked.
    ///         Some(unsafe { RawValue::from_str_unchecked(text) })
    ///     }
    /// }
    ///
    /// let mut table = Table { rows: Vec::new() };
    /// table.insert(" [1.50, 2]\n")?;
    /// assert_eq!(table.row(0).map(RawValue::as_str), Some("[1.50, 2]"));
    /// # Ok::<(), ParseError>(())
    /// ```
    ///
    /// # Safety
    ///
    /// `text` has to be one JSON value with nothing around it, not even whitespace. That's a text that
    /// [`parse`](RawValue::parse) returns as it is, or one that it refuses for its length alone.
    ///
    /// Everything that takes a `RawValue` relies on this, as code relies on a `str` being UTF-8, and unsafe code may
    /// too. With any other text the behaviour is undefined, here and wherever the raw value goes.
    ///
    /// # Panics
    ///
    /// In a build with debug assertions, if `text` breaks that rule. Other builds don't look at it.
    #[expect(unsafe_code, reason = "the caller answers for the text, which every other `RawValue` has from a check")]
    #[must_use]
    pub unsafe fn from_str_unchecked(text: &str) -> &RawValue {
        debug_assert!(is_value_alone(text), "{NOT_A_VALUE_ALONE}");
        RawValue::from_text(text)
    }

    /// Keeps a text as a raw value without checking it.
    ///
    /// It's [`from_str_unchecked`](RawValue::from_str_unchecked) for a `String` that you don't need anymore, as
    /// `Box::<RawValue>::try_from` is for [`parse`](RawValue::parse). The box is exactly as large as the text, so a
    /// `String` with room to spare may move.
    ///
    /// ```
    /// use jstrict::RawValue;
    ///
    /// /// An array of `items`, each written as it is.
    /// fn array_of(items: &[&RawValue]) -> Box<RawValue> {
    ///     let mut text = String::from("[");
    ///     for (position, item) in items.iter().enumerate() {
    ///         if position > 0 {
    ///             text.push(',');
    ///         }
    ///         text.push_str(item.as_str());
    ///     }
    ///     text.push(']');
    ///     // SAFETY: values with commas between them and brackets around them are an array (RFC 8259 section 5).
    ///     unsafe { RawValue::from_string_unchecked(text) }
    /// }
    ///
    /// let items = [RawValue::parse("1.50")?, RawValue::parse(r#"{"a": null}"#)?];
    /// assert_eq!(array_of(&items).as_str(), r#"[1.50,{"a": null}]"#);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Safety
    ///
    /// Same as [`from_str_unchecked`](RawValue::from_str_unchecked).
    ///
    /// # Panics
    ///
    /// Same as [`from_str_unchecked`](RawValue::from_str_unchecked).
    #[expect(unsafe_code, reason = "the caller answers for the text, which every other `RawValue` has from a check")]
    #[must_use]
    pub unsafe fn from_string_unchecked(text: String) -> Box<RawValue> {
        debug_assert!(is_value_alone(&text), "{NOT_A_VALUE_ALONE}");
        RawValue::from_box(text.into_boxed_str())
    }
}

/// What a build with debug assertions says about the text of an unchecked [`RawValue`] that breaks the rule.
const NOT_A_VALUE_ALONE: &str = "the text of an unchecked `RawValue` has to be one JSON value with nothing around it";

/// Whether `text` is one JSON value with nothing around it, which is what a [`RawValue`] holds.
///
/// A text that's too long for a parse, or for the memory that the check needs, counts as one. A raw value has no limit
/// of length, because a value that was built in memory can be written into one.
fn is_value_alone(text: &str) -> bool {
    match read::check_value(text) {
        Ok(value) => value.len() == text.len(),
        Err(error) => error.kind() == ParseErrorKind::InputTooLarge,
    }
}

/// Checks a JSON text and keeps it, without the whitespace around the value.
///
/// The check doesn't copy the text, but its buffer grows by 64 bytes if it has none to spare. The box is exactly as
/// large as the value.
///
/// ```
/// use jstrict::RawValue;
///
/// let raw: Box<RawValue> = String::from("[1, 2]").try_into()?;
/// assert_eq!(raw.as_str(), "[1, 2]");
/// # Ok::<(), jstrict::ParseError>(())
/// ```
impl TryFrom<String> for Box<RawValue> {
    type Error = ParseError;

    fn try_from(text: String) -> Result<Box<RawValue>, ParseError> {
        read::check_value_owned(text).map(|text| RawValue::from_box(text.into_boxed_str()))
    }
}

impl FromStr for Value {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Value, ParseError> {
        Value::parse(text)
    }
}

impl FromStr for Document {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Document, ParseError> {
        Document::parse(text)
    }
}
