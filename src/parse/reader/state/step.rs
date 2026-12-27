//! The step from one token to the next.
//!
//! A step is a call for each token, so whatever a text needs only once is in a function of its own. Each way through a
//! step ends with the answer of [`Reader::next`](crate::Reader), which is written where the caller wants it. If a part
//! of the step returned a token of another type, it would have to be copied, and the copy takes longer than reading a
//! short token.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    kind::Container,
    memory::{self, NoMemory},
    number::Number,
    parse::{
        ParseError,
        escape,
        fault::{Fault, FaultKind},
        reader::{
            state::{Next, State},
            stop::Stop,
            text::ReaderText,
            token::Token,
        },
        source::{Byte, Source},
        token::{Behind, Literal, Tokens, literal, no_key, no_value},
    },
    scan::level::Level,
    span::Span,
};
use alloc::borrow::Cow;

/// What a step returns: a token, the error that has stopped the reader, or `None` at the end of the text and after an
/// error.
pub(in crate::parse::reader) type Step<'a> = Option<Result<Token<'a>, ParseError>>;

/// What a step does with a string that has an escape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::parse::reader) enum Strings {
    /// The caller gets it, so it's copied out of the buffer.
    Keep,
    /// Nobody looks at it, so it's only checked.
    Skip,
}

/// Goes on with the value of a `Result`, or stops the reader at its [`Fault`].
macro_rules! or_stop {
    ($state:ident, $text:ident, $result:expr) => {
        match $result {
            Ok(value) => value,
            Err(fault) => return Some(Err($state.stop($text, Stop::Fault(fault)))),
        }
    };
}

impl<'a> State<'a> {
    /// Reads the next token. `tokens` are those of `text`, and the token borrows from it.
    #[inline(always)]
    pub(in crate::parse::reader) fn step<'t, L: Level>(&mut self, tokens: Tokens<'t, L>, text: &ReaderText<'a>, strings: Strings) -> Step<'a> {
        let source = tokens.source();
        let place = source.place(self.last.end());
        let (first, behind) = match self.next {
            Next::BehindMember => match or_stop!(self, text, tokens.behind_value(Container::Object, tokens.token(place))) {
                Behind::Next(first) => return self.key(tokens, text, first, strings),
                Behind::Closed(end) => return Some(Ok(closing(self.close(source.offset(end))))),
            },
            Next::Value => (or_stop!(self, text, tokens.colon(place)), Next::BehindMember),
            Next::BehindItem => match or_stop!(self, text, tokens.behind_value(Container::Array, tokens.token(place))) {
                Behind::Next(first) => (first, Next::BehindItem),
                Behind::Closed(end) => return Some(Ok(closing(self.close(source.offset(end))))),
            },
            Next::FirstKey => {
                let first = tokens.token(place);
                if first.value() == b'}' {
                    return Some(Ok(closing(self.close(source.offset(first.behind())))));
                }
                return self.key(tokens, text, first, strings);
            }
            Next::FirstItem => {
                let first = tokens.token(place);
                if first.value() == b']' {
                    return Some(Ok(closing(self.close(source.offset(first.behind())))));
                }
                (first, Next::BehindItem)
            }
            Next::Text => (tokens.token(place), Next::End),
            Next::End => {
                or_stop!(self, text, tokens.end(tokens.token(place)).and_then(|()| text.end().map_or(Ok(()), Err)));
                self.next = Next::Nothing;
                return None;
            }
            Next::Nothing => return None,
        };
        self.start(tokens, text, first, behind, strings)
    }

    /// Reads the key that starts with `first`.
    #[inline(always)]
    fn key<'t, L: Level>(&mut self, tokens: Tokens<'t, L>, text: &ReaderText<'a>, first: Byte<'t>, strings: Strings) -> Step<'a> {
        let source = tokens.source();
        if first.value() != b'"' {
            return Some(Err(self.stop(text, Stop::Fault(no_key(source, first, self.inner.children)))));
        }
        let start = source.offset(first.place());
        // The keys of an object are looked at later on if it can't have a duplicate one.
        let strings = if self.names.is_some() { Strings::Keep } else { strings };
        let before = self.last;
        let mut key = or_stop!(self, text, self.string(source, text.text(), first, tokens.key_end(first), strings));
        if let Some(names) = &mut self.names {
            key = match names.add(key, start) {
                Ok(key) => key,
                Err(stop) => {
                    self.last = before;
                    return Some(Err(self.stop(text, stop)));
                }
            };
        }
        self.inner.children += 1;
        self.inner.key = start;
        self.next = Next::Value;
        Some(Ok(Token::Key(key)))
    }

    /// Reads the value that starts with `first`, or only the bracket that opens it. `behind` comes next after a value
    /// that is one token.
    #[inline(always)]
    fn start<'t, L: Level>(&mut self, tokens: Tokens<'t, L>, text: &ReaderText<'a>, first: Byte<'t>, behind: Next, strings: Strings) -> Step<'a> {
        let source = tokens.source();
        let start = source.offset(first.place());
        match first.value() {
            b'"' => {
                or_stop!(self, text, self.count(start));
                let string = or_stop!(self, text, self.string(source, text.text(), first, tokens.key_end(first), strings));
                self.pass_value(start, behind);
                Some(Ok(Token::String(string)))
            }
            b'{' => {
                or_stop!(self, text, self.enter(Container::Object, start, behind));
                Some(Ok(Token::StartObject))
            }
            b'[' => {
                or_stop!(self, text, self.enter(Container::Array, start, behind));
                Some(Ok(Token::StartArray))
            }
            b'-' | b'0'..=b'9' => {
                or_stop!(self, text, self.count(start));
                let end = source.offset(or_stop!(self, text, tokens.number_end(first)));
                self.last = Span::new(start, end);
                self.pass_value(start, behind);
                Some(Ok(Token::Number(Number::from_text(text.text().get(start..end).unwrap_or_default()))))
            }
            byte => {
                if matches!(byte, b'f' | b'n' | b't') {
                    or_stop!(self, text, self.count(start));
                }
                let Some((literal, length)) = literal(first) else {
                    let (within, children) = self.innermost().map_or((None, 0), |open| (Some(open.container), open.children + 1));
                    return Some(Err(self.stop(text, Stop::Fault(no_value(source, first, within, children)))));
                };
                self.last = Span::new(start, start + length);
                self.pass_value(start, behind);
                Some(Ok(match literal {
                    Literal::Null => Token::Null,
                    Literal::True => Token::Bool(true),
                    Literal::False => Token::Bool(false),
                }))
            }
        }
    }

    /// Reads the string whose opening quotation mark is `quote`, up to `end`, which is the closing one or the first
    /// byte that isn't part of the text as it is.
    #[inline(always)]
    fn string<'t>(&mut self, source: Source<'t>, text: &'a str, quote: Byte<'t>, end: Byte<'t>, strings: Strings) -> Result<Cow<'a, str>, Fault> {
        let start = source.offset(quote.place());
        if end.value() != b'"' {
            return self.decode(source, start, end, strings);
        }
        let last = source.offset(end.place());
        self.last = Span::new(start, last + 1);
        Ok(Cow::Borrowed(text.get(start + 1..last).unwrap_or_default()))
    }

    /// Reads the rest of the string at `start`, from `end` on, where the first escape is.
    #[inline(never)]
    fn decode<'t>(&mut self, source: Source<'t>, start: usize, end: Byte<'t>, strings: Strings) -> Result<Cow<'a, str>, Fault> {
        self.decoded.clear();
        let (number, behind) = escape::decode(source, start + 1, end, &mut self.decoded)?;
        let string = match strings {
            Strings::Keep => {
                let copy = memory::copy(self.decoded.get(number).unwrap_or_default(), 0);
                Cow::Owned(copy.map_err(|NoMemory| Fault::new(FaultKind::NoMemory, start))?)
            }
            Strings::Skip => Cow::Borrowed(""),
        };
        self.last = Span::new(start, behind);
        Ok(string)
    }
}

/// Returns the token for the end of `container`.
#[inline(always)]
fn closing<'a>(container: Container) -> Token<'a> {
    match container {
        Container::Array => Token::EndArray,
        Container::Object => Token::EndObject,
    }
}
