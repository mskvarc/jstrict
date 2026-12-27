//! What you can ask of the parser.

use crate::{
    document::Document,
    parse::{
        ParseError,
        limits::{DuplicateKeys, Limits},
        read,
        reader::{Reader, ReaderText},
    },
    value::Value,
};
use alloc::vec::Vec;

/// What the parser refuses.
///
/// Without any option it accepts every text in the grammar of RFC 8259, except one with an escape for half of a
/// surrogate pair, such as `"\uD800"`, because a Rust string can't hold that. Section 9 of the RFC allows limits on the
/// contents of strings. A byte order mark isn't part of the grammar. Section 8.1 lets a parser treat it as an error,
/// and this one does.
///
/// Each option refuses more. You can put the options in a constant.
///
/// ```
/// use jstrict::{ParseErrorKind, ParseOptions};
///
/// const REQUESTS: ParseOptions = ParseOptions::new().reject_duplicate_keys().max_depth(64);
///
/// let body = REQUESTS.parse_document(r#"{"user": "ada", "user": "root"}"#);
/// assert_eq!(
///     body.map_err(|error| error.kind()).err(),
///     Some(ParseErrorKind::DuplicateKey)
/// );
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParseOptions {
    /// How many containers can be around a value, or `None` for no limit.
    max_depth: Option<usize>,
    /// How many values the text can have, or `None` for no limit.
    max_values: Option<usize>,
    /// What happens to a duplicate key.
    duplicate_keys: DuplicateKeys,
}

impl ParseOptions {
    /// Creates options that refuse nothing beyond what the docs of the type say.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// assert!(
    ///     ParseOptions::new()
    ///         .parse_value(r#"{"a": 1, "a": 2}"#)
    ///         .is_ok()
    /// );
    /// ```
    #[must_use]
    pub const fn new() -> ParseOptions {
        ParseOptions {
            max_depth: None,
            max_values: None,
            duplicate_keys: DuplicateKeys::Keep,
        }
    }

    /// Refuses a text in which arrays and objects nest more than `levels` deep.
    ///
    /// `[1]` has one level and `[[1]]` has two. With 0, only a value that is neither gets through. The error is
    /// [`DepthLimit`](crate::ParseErrorKind::DepthLimit) at the first bracket that's too deep, and the parser stops
    /// there. The crate itself reads, writes and drops values of any depth, so this limit protects code of yours that
    /// recurses.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// let options = ParseOptions::new().max_depth(2);
    /// assert!(options.parse_value(r#"{"a": [1]}"#).is_ok());
    /// assert!(options.parse_value(r#"{"a": [[]]}"#).is_err());
    /// ```
    #[must_use]
    pub const fn max_depth(mut self, levels: usize) -> ParseOptions {
        self.max_depth = Some(levels);
        self
    }

    /// Refuses a text with more than `values` values.
    ///
    /// Every value counts, an array or an object as much as a number, but keys don't. So `[1, {"a": 2}]` has 4, and
    /// with 0 no text gets through. The error is [`ValueLimit`](crate::ParseErrorKind::ValueLimit) at the first
    /// character of the value that's one too many, and the parser stops there.
    ///
    /// A document or a value can take ten times the memory of its text or more, for example if the text has many short
    /// numbers. This option puts a bound on that, because an object can't have more keys than values. The parser copies
    /// the text first, so if it comes from outside, limit its length too.
    ///
    /// ```
    /// use jstrict::{ParseErrorKind, ParseOptions};
    ///
    /// const REQUEST: ParseOptions = ParseOptions::new().max_depth(64).max_values(4);
    ///
    /// assert!(REQUEST.parse_document(r#"[1, {"a": 2}]"#).is_ok());
    /// if let Err(error) = REQUEST.parse_document("[1, 2, 3, 4]") {
    ///     assert_eq!(error.kind(), ParseErrorKind::ValueLimit);
    ///     assert_eq!(error.location().column(), 11);
    /// }
    /// ```
    #[must_use]
    pub const fn max_values(mut self, values: usize) -> ParseOptions {
        self.max_values = Some(values);
        self
    }

    /// Refuses a text in which an object has two members with the same key.
    ///
    /// Keys are compared after their escapes are decoded, so `"a"` and `"\u0061"` are the same. The error is
    /// [`DuplicateKey`](crate::ParseErrorKind::DuplicateKey), and it has the locations of both keys.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// let options = ParseOptions::new().reject_duplicate_keys();
    /// if let Err(error) = options.parse_value("{\n  \"id\": 7,\n  \"id\": 8\n}") {
    ///     assert_eq!(
    ///         error.to_string(),
    ///         r#"duplicate key "id" at line 3, column 3, first at line 2, column 3"#
    ///     );
    /// }
    /// ```
    #[must_use]
    pub const fn reject_duplicate_keys(mut self) -> ParseOptions {
        self.duplicate_keys = DuplicateKeys::Reject;
        self
    }

    /// Parses a JSON text into a value, as [`Value::parse`] does.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// let value = ParseOptions::new().max_depth(8).parse_value("[1, 2]")?;
    /// assert_eq!(value.to_string(), "[1,2]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first thing in the text that these options don't accept, with its location. You get
    /// [`InputTooLarge`](crate::ParseErrorKind::InputTooLarge) for a text over `u32::MAX` bytes, or one that doesn't
    /// fit into memory.
    pub fn parse_value(&self, text: impl AsRef<[u8]>) -> Result<Value, ParseError> {
        read::read_value(text.as_ref(), self.limits())
    }

    /// Parses a JSON text into a document with a copy of the text, as [`Document::parse`] does.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// let doc = ParseOptions::new().max_depth(8).parse_document("[1, 2]")?;
    /// assert_eq!(doc.source(), "[1, 2]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first thing in the text that these options don't accept, with its location. You get
    /// [`InputTooLarge`](crate::ParseErrorKind::InputTooLarge) for a text over `u32::MAX` bytes, or one that doesn't
    /// fit into memory.
    pub fn parse_document(&self, text: impl AsRef<[u8]>) -> Result<Document, ParseError> {
        read::read_document(text.as_ref(), self.limits())
    }

    /// Parses a JSON text into a document that keeps the buffer you pass in, as [`Document::parse_owned`] does.
    ///
    /// ```
    /// use jstrict::ParseOptions;
    ///
    /// let body = String::from("[1, 2]");
    /// let doc = ParseOptions::new()
    ///     .max_depth(8)
    ///     .parse_document_owned(body)?;
    /// assert_eq!(doc.source(), "[1, 2]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`parse_document`](ParseOptions::parse_document). The buffer is dropped in that case.
    pub fn parse_document_owned(&self, text: impl Into<Vec<u8>>) -> Result<Document, ParseError> {
        read::read_document_owned(text.into(), self.limits())
    }

    /// Starts to read a text token by token, as [`Reader::new`] does, and refuses what these options refuse.
    ///
    /// The error comes when the reader gets to what's refused. If duplicate keys are refused, the reader keeps the keys
    /// of the objects it's inside of, and otherwise it keeps none.
    ///
    /// ```
    /// use jstrict::{ParseErrorKind, ParseOptions};
    ///
    /// let strict = ParseOptions::new().reject_duplicate_keys().max_values(1000);
    /// let mut reader = strict.reader(r#"{"a": 1, "b": {"a": 2}, "a": 3}"#);
    /// let error = reader.find_map(Result::err);
    /// assert_eq!(
    ///     error.map(|error| (error.kind(), error.location().column())),
    ///     Some((ParseErrorKind::DuplicateKey, 25))
    /// );
    /// ```
    #[must_use]
    pub fn reader<'a>(&self, text: &'a str) -> Reader<'a> {
        Reader::with_limits(ReaderText::new(text, self.limits()), self.limits())
    }

    /// Same as [`reader`](ParseOptions::reader), for bytes that may not be UTF-8, as [`Reader::from_bytes`] reads them.
    ///
    /// ```
    /// use jstrict::{ParseErrorKind, ParseOptions};
    ///
    /// let mut reader = ParseOptions::new().max_depth(1).reader_from_bytes(b"[[]]");
    /// let error = reader.find_map(Result::err);
    /// assert_eq!(
    ///     error.map(|error| error.kind()),
    ///     Some(ParseErrorKind::DepthLimit)
    /// );
    /// ```
    #[must_use]
    pub fn reader_from_bytes<'a>(&self, bytes: &'a [u8]) -> Reader<'a> {
        Reader::with_limits(ReaderText::from_bytes(bytes, self.limits()), self.limits())
    }

    /// The options as limits of a parse.
    fn limits(&self) -> Limits {
        Limits {
            max_depth: self.max_depth,
            max_values: self.max_values,
            duplicate_keys: self.duplicate_keys,
            ..Limits::NONE
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::parse::ParseOptions;

    #[test]
    fn the_default_is_the_one_of_new() {
        assert_eq!(ParseOptions::default(), ParseOptions::new());
    }

    #[test]
    fn options_add_up_in_any_order() {
        const LEFT: ParseOptions = ParseOptions::new().max_depth(3).reject_duplicate_keys().max_values(9);
        const RIGHT: ParseOptions = ParseOptions::new().max_values(9).reject_duplicate_keys().max_depth(3);
        assert_eq!(LEFT, RIGHT);
        assert_ne!(LEFT, ParseOptions::new());
        assert_ne!(ParseOptions::new().max_values(3), ParseOptions::new().max_depth(3));
    }
}
