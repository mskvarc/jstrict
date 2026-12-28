//! Reads a text token by token, without keeping it.
//!
//! [`Reader`] goes through a text with the same token functions as the parser core, so it accepts the same texts and
//! finds the same faults. `state` has its position and takes the steps, `names` finds duplicate keys, `text` holds the
//! copy of the text that the steps read from, `token` is what the caller gets, and `stop` makes the error.
//! `pass` takes a whole value at once, for a caller who doesn't want its tokens.

mod names;
mod pass;
mod state;
mod stop;
#[cfg(test)]
mod tests;
mod text;
mod token;

pub(super) use crate::parse::reader::text::ReaderText;
pub use crate::parse::reader::token::Token;

use crate::{
    kind::Container,
    location::Location,
    parse::{
        ParseError,
        limits::Limits,
        reader::state::{State, Step, Strings},
        source::{Reading, Source, whitespace::Indentation},
        text_of_string,
        token::Tokens,
    },
    pointer,
    raw_value::RawValue,
    scan::{baseline, end_of_string},
    span::Span,
};
use alloc::{borrow::Cow, string::String};
use core::{fmt, iter::FusedIterator};

/// Reads a JSON text token by token, for code that checks, counts or picks out something and doesn't need the rest.
///
/// It's an iterator over [`Token`]s. It keeps a copy of the text and the containers it's inside of, so its memory
/// doesn't grow with the number of values, and you can stop anywhere. If you need most of the values, parse a
/// [`Document`](crate::Document). It's easier to use, and it lets you look at a value more than once. A text full of
/// strings with escapes is also read faster that way, because the reader copies each of them into a `String`.
///
/// ```
/// use jstrict::{ParseError, Reader, Token};
///
/// /// How many numbers there are in a text.
/// fn count_numbers(text: &str) -> Result<usize, ParseError> {
///     let mut count = 0;
///     for token in Reader::new(text) {
///         if let Token::Number(_) = token? {
///             count += 1;
///         }
///     }
///     Ok(count)
/// }
///
/// assert_eq!(count_numbers(r#"{"a": [1, 2.50], "b": "3"}"#)?, 2);
/// assert!(count_numbers("[1, 2").is_err());
/// # Ok::<(), ParseError>(())
/// ```
///
/// It takes the texts that [`Document::parse`](crate::Document::parse) takes and stops at the first fault with the same
/// error. A text is only checked up to the last token you asked for, so **don't trust a text before the reader has
/// returned `None` and no call has returned an error**. After an error it returns `None` too, so use `?` on each token.
/// Even the last token before an error can be cut short: `[01]` gives the number `0` and then the error. To limit the
/// text or to refuse duplicate keys, start with [`ParseOptions::reader`](crate::ParseOptions::reader).
///
/// # Taking or skipping a whole value
///
/// [`read_raw`](Reader::read_raw) returns the text of the value that the last token belongs to, and reads on to its
/// end. After a key, that's the value of the member. This finds one member and skips the others:
///
/// ```
/// use jstrict::{ParseError, RawValue, Reader, Token};
///
/// fn payload(message: &str) -> Result<Option<&RawValue>, ParseError> {
///     let mut payload = None;
///     let mut reader = Reader::new(message);
///     while let Some(token) = reader.next() {
///         if let Token::Key(key) = token? {
///             let value = reader.read_raw()?;
///             if key == "payload" {
///                 payload = Some(value);
///             }
///         }
///     }
///     Ok(payload)
/// }
///
/// let message = r#"{"id": 7, "meta": {"payload": 0}, "payload": [1.50]}"#;
/// assert_eq!(payload(message)?.map(RawValue::as_str), Some("[1.50]"));
/// # Ok::<(), ParseError>(())
/// ```
///
/// For the items of an array, call `next` and then `read_raw`. `next` starts an item or ends the array:
///
/// ```
/// use jstrict::{Reader, Token};
///
/// let mut reader = Reader::new(r#"[{"id": 1}, 2, [3]]"#);
/// let mut items = Vec::new();
/// if let Some(Token::StartArray) = reader.next().transpose()? {
///     while let Some(token) = reader.next().transpose()? {
///         if token == Token::EndArray {
///             break;
///         }
///         items.push(reader.read_raw()?.as_str());
///     }
/// }
/// assert_eq!(items, [r#"{"id": 1}"#, "2", "[3]"]);
/// # Ok::<(), jstrict::ParseError>(())
/// ```
///
/// # Memory
///
/// The tokens are read from a copy of the text. A short text is copied into the reader itself, and a longer one takes
/// one allocation of its length. A string with an escape takes one of its own.
pub struct Reader<'a> {
    /// The text.
    text: ReaderText<'a>,
    /// Where it is.
    state: State<'a>,
    /// What the lines of the text have looked like so far.
    lines: Indentation,
}

impl<'a> Reader<'a> {
    /// Starts to read `text`.
    ///
    /// ```
    /// use jstrict::{Reader, Token};
    ///
    /// let mut reader = Reader::new("[true]");
    /// assert_eq!(reader.next(), Some(Ok(Token::StartArray)));
    /// assert_eq!(reader.next(), Some(Ok(Token::Bool(true))));
    /// assert_eq!(reader.next(), Some(Ok(Token::EndArray)));
    /// assert_eq!(reader.next(), None);
    /// ```
    #[must_use]
    pub fn new(text: &'a str) -> Reader<'a> {
        Reader::with_limits(ReaderText::new(text, Limits::NONE), Limits::NONE)
    }

    /// Starts to read bytes that may not be UTF-8.
    ///
    /// All of them are checked now, but the error comes when the reader gets there, because the text before it can have
    /// a fault of its own.
    ///
    /// ```
    /// use jstrict::{ParseErrorKind, Reader};
    ///
    /// let error = Reader::from_bytes(b"[1, \"\xff\"]").find_map(Result::err);
    /// assert_eq!(
    ///     error.map(|error| error.kind()),
    ///     Some(ParseErrorKind::InvalidUtf8)
    /// );
    /// ```
    #[must_use]
    pub fn from_bytes(bytes: &'a [u8]) -> Reader<'a> {
        Reader::with_limits(ReaderText::from_bytes(bytes, Limits::NONE), Limits::NONE)
    }

    /// Creates a reader in front of `text` that refuses what is past `limits`.
    pub(super) fn with_limits(text: ReaderText<'a>, limits: Limits) -> Reader<'a> {
        Reader {
            text,
            state: State::new(limits),
            lines: Indentation::START,
        }
    }

    /// Returns the text of the value that the last token belongs to, as written, and reads on to the end of that
    /// value.
    ///
    /// | The last token | You get | It reads on |
    /// | --- | --- | --- |
    /// | none yet | the value of the whole text | to the end of the text |
    /// | [`Key`](Token::Key) | the value of the member | to its end |
    /// | a string, a number or a literal | that value | no further |
    /// | [`StartArray`](Token::StartArray) or [`StartObject`](Token::StartObject) | the whole array or object | to its closing bracket |
    /// | [`EndArray`](Token::EndArray) or [`EndObject`](Token::EndObject) | the array or object that has just ended | no further |
    ///
    /// It says the same as calling `next` until the value has ended, and takes less time. So everything in it is checked,
    /// and [`depth`](Reader::depth), [`span`](Reader::span) and [`path`](Reader::path) are about its last token
    /// afterwards. The result borrows from the text and not from the reader. To skip a value, call `read_raw()?` and drop
    /// what it returns. Don't drop the error, because `next` won't return it again.
    ///
    /// ```
    /// use jstrict::{RawValue, Reader, Token};
    ///
    /// let mut reader = Reader::new(r#"{"skip": [1, 2], "take": {"a": 1.50}}"#);
    /// assert_eq!(reader.next(), Some(Ok(Token::StartObject)));
    /// assert_eq!(reader.next(), Some(Ok(Token::Key("skip".into()))));
    /// reader.read_raw()?;
    /// assert_eq!(reader.next(), Some(Ok(Token::Key("take".into()))));
    /// assert_eq!(
    ///     reader.read_raw().map(RawValue::as_str),
    ///     Ok(r#"{"a": 1.50}"#)
    /// );
    /// assert_eq!(reader.next(), Some(Ok(Token::EndObject)));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first fault up to the end of the value. If there was an error before, it's the same one again.
    #[doc(alias = "skip")]
    #[doc(alias = "skip_value")]
    pub fn read_raw(&mut self) -> Result<&'a RawValue, ParseError> {
        if let Some(error) = self.state.error() {
            return Err(error.clone());
        }
        let is_whole_text = self.state.is_in_front();
        if self.state.value().is_none() {
            self.skip()?;
        }
        if self.state.has_opened() && !self.state.pass(&self.text) {
            let open = self.state.open_containers();
            while self.state.open_containers() >= open {
                self.skip()?;
            }
        }
        if is_whole_text {
            self.skip()?;
        }
        let start = self.state.value().unwrap_or_default();
        let value = self.text.text().get(start..self.span().end());
        Ok(RawValue::from_text(value.unwrap_or_default()))
    }

    /// Returns how many arrays and objects are around the value that the last token belongs to.
    ///
    /// It's the same at the two brackets of a container, and the same for a key as for its value. That's also the number
    /// of steps in [`path`](Reader::path), and what [`depth`](crate::iter::ValueRefWalk::depth) of a walk says about the
    /// value.
    ///
    /// ```
    /// use jstrict::Reader;
    ///
    /// let mut reader = Reader::new("[[1], 2]");
    /// let mut depths = Vec::new();
    /// while let Some(token) = reader.next() {
    ///     token?;
    ///     depths.push(reader.depth());
    /// }
    /// assert_eq!(depths, [0, 1, 2, 1, 1, 0]);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn depth(&self) -> usize {
        // No other token starts with one of these.
        let bracket = self.text.text().as_bytes().get(self.span().range());
        self.state.open_containers() - usize::from(matches!(bracket, Some(b"[" | b"{")))
    }

    /// Returns the bytes that the last token takes up in the text, with the quotes of a string or a key.
    ///
    /// Before the first token it's empty, and after an error it's still that of the last token.
    ///
    /// ```
    /// use jstrict::{Reader, Token};
    ///
    /// let mut reader = Reader::new(r#"["a\n"]"#);
    /// assert!(reader.any(|token| matches!(token, Ok(Token::String(_)))));
    /// assert_eq!(reader.span().range(), 1..6);
    /// ```
    #[must_use]
    pub fn span(&self) -> Span {
        self.state.last()
    }

    /// Returns the line and column of the last token.
    ///
    /// This counts the lines from the start of the text each time, so ask for it when you have found something and not
    /// for each token. [`span`](Reader::span) costs nothing.
    ///
    /// ```
    /// use jstrict::{Reader, Token};
    ///
    /// let mut reader = Reader::new("{\n  \"port\": 80\n}");
    /// assert!(reader.any(|token| matches!(token, Ok(Token::Number(_)))));
    /// let location = reader.location();
    /// assert_eq!((location.line(), location.column()), (2, 11));
    /// ```
    #[must_use]
    pub fn location(&self) -> Location {
        Location::new(self.text.text(), self.span())
    }

    /// Returns the path to the last token, as a JSON Pointer (RFC 6901).
    ///
    /// For a key it's the path of its member, and for a bracket that of the array or object. It's empty for the value
    /// of the whole text and before the first token. After an error it's still that of the last token. The path to the
    /// fault is `error.location().path_in(text)`.
    ///
    /// Each call builds a new `String`, so ask for it when you have found something and not for each token.
    ///
    /// ```
    /// use jstrict::{Reader, Token};
    ///
    /// let mut reader = Reader::new(r#"{"items": [{"price": null}]}"#);
    /// assert!(reader.any(|token| token == Ok(Token::Null)));
    /// assert_eq!(reader.path(), "/items/0/price");
    /// ```
    #[must_use]
    pub fn path(&self) -> String {
        let mut path = String::new();
        // The container that the last token has opened has no part yet, so it adds no step.
        for open in self.state.open().filter(|open| open.children > 0) {
            match open.container {
                Container::Array => pointer::push_index(&mut path, open.children as usize - 1),
                Container::Object => pointer::push_key(&mut path, &self.key_at(open.key)),
            }
        }
        path
    }

    /// Returns the key that starts at `start`, which the reader has read before.
    fn key_at(&self, start: usize) -> Cow<'a, str> {
        let from_here = self.text.text().get(start..).unwrap_or_default();
        text_of_string(from_here.get(..end_of_string(from_here.as_bytes())).unwrap_or_default())
    }

    /// Reads the next token.
    #[inline]
    fn advance(&mut self, strings: Strings) -> Step<'a> {
        let reading = Reading::after(self.text.lend(), self.lines);
        let step = self.state.step(Tokens::new(Source::new(&reading), baseline()), &self.text, strings);
        self.lines = reading.lines();
        step
    }

    /// Like [`Reader::advance`], for a token that nobody gets.
    fn skip(&mut self) -> Result<(), ParseError> {
        match self.advance(Strings::Skip) {
            Some(Err(error)) => Err(error),
            Some(Ok(_)) | None => Ok(()),
        }
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Result<Token<'a>, ParseError>;

    #[inline]
    fn next(&mut self) -> Option<Result<Token<'a>, ParseError>> {
        self.advance(Strings::Keep)
    }
}

impl FusedIterator for Reader<'_> {}

/// `Debug` writes where the reader is and not the text, which can be long.
impl fmt::Debug for Reader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("span", &self.span().range())
            .field("path", &self.path())
            .finish_non_exhaustive()
    }
}
