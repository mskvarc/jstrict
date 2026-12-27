//! The tokens of a text (RFC 8259 section 2), one function for each.
//!
//! Everything that reads JSON goes from one token to the next with [`Tokens`]: the parser core, and whatever reads a
//! text without keeping it. So all of them accept the same texts and find the same faults.
//!
//! A reader holds the first byte of the next token, together with its place. Each function takes that byte, and it
//! returns the place after the token or, if only one kind of token can follow, the first byte of that one. None of them
//! remembers which containers are open. That's up to the reader.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    kind::Container,
    number::grammar,
    parse::{
        expected::Expected,
        fault::Fault,
        source::{Byte, Place, Source},
    },
    scan::level::Level,
};

/// A text, and the instructions to read it with.
#[derive(Clone, Copy)]
pub(super) struct Tokens<'a, L> {
    /// The text.
    source: Source<'a>,
    /// What the CPU can do.
    level: L,
}

/// The literals (RFC 8259 section 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Literal {
    /// `null`.
    Null,
    /// `false`.
    False,
    /// `true`.
    True,
}

/// What comes after a value in a container.
pub(super) enum Behind<'a> {
    /// A comma. This is the first byte of the token after it.
    Next(Byte<'a>),
    /// The end of the container. This is the place after its bracket.
    Closed(Place<'a>),
}

impl<'a, L: Level> Tokens<'a, L> {
    /// Creates the tokens of `source`.
    #[inline(always)]
    pub(super) fn new(source: Source<'a>, level: L) -> Tokens<'a, L> {
        Tokens { source, level }
    }

    /// Returns the text.
    #[inline(always)]
    pub(super) fn source(self) -> Source<'a> {
        self.source
    }

    /// Returns the first byte of the first token.
    #[inline(always)]
    pub(super) fn first(self) -> Byte<'a> {
        self.token(self.source.start())
    }

    /// Returns the first byte of the next token from `place` on, after any whitespace. At the end of the text, that's a
    /// zero byte.
    #[inline(always)]
    pub(super) fn token(self, place: Place<'a>) -> Byte<'a> {
        place.token(self.level)
    }

    /// Returns the end of a string that's a value, where `quote` is its opening quotation mark. That's its closing one
    /// or, if something else comes first, the backslash of an escape or the byte that can't be in a string.
    #[inline(always)]
    pub(super) fn string_end(self, quote: Byte<'a>) -> Byte<'a> {
        quote.behind().string_end(self.level)
    }

    /// Like [`Tokens::string_end`], for a key, whose length is easy to predict.
    #[inline(always)]
    pub(super) fn key_end(self, quote: Byte<'a>) -> Byte<'a> {
        quote.behind().key_end(self.level)
    }

    /// Reads the colon after a key that ends at `place`. Returns the first byte of the value.
    #[inline(always)]
    pub(super) fn colon(self, place: Place<'a>) -> Result<Byte<'a>, Fault> {
        let colon = self.token(place);
        if colon.value() != b':' {
            return Err(self.source.unexpected(Expected::Colon, colon.place()));
        }
        Ok(self.token(colon.behind()))
    }

    /// Returns the place after the number that starts with `first`.
    #[inline(always)]
    pub(super) fn number_end(self, first: Byte<'a>) -> Result<Place<'a>, Fault> {
        match grammar::end(first) {
            Ok(end) => Ok(end.place()),
            Err(fault) => Err(self.source.unexpected(Expected::Digit, fault.place())),
        }
    }

    /// Reads what follows a value in `container`, where `token` is the first byte of the token after the value.
    #[inline(always)]
    pub(super) fn behind_value(self, container: Container, token: Byte<'a>) -> Result<Behind<'a>, Fault> {
        match (container, token.value()) {
            (_, b',') => Ok(Behind::Next(self.token(token.behind()))),
            (Container::Object, b'}') | (Container::Array, b']') => Ok(Behind::Closed(token.behind())),
            _ => Err(no_end(self.source, token, Some(container))),
        }
    }

    /// Checks that nothing follows the value of the text, where `token` is the first byte of the token after it.
    #[inline(always)]
    pub(super) fn end(self, token: Byte<'a>) -> Result<(), Fault> {
        if token.value() == 0 && self.source.is_end(token.place()) {
            Ok(())
        } else {
            Err(no_end(self.source, token, None))
        }
    }
}

/// Returns the literal that starts with `first`, and its length, or `None` if it's none of the three.
#[inline(always)]
pub(super) fn literal(first: Byte<'_>) -> Option<(Literal, usize)> {
    let place = first.place();
    if place.starts_with(b"true") {
        Some((Literal::True, 4))
    } else if place.starts_with(b"null") {
        Some((Literal::Null, 4))
    } else if place.starts_with(b"false") {
        Some((Literal::False, 5))
    } else {
        None
    }
}

/// Returns the fault for `first`, which can't start a value although one has to start there. It's directly in `within`,
/// which has `children` children including this one. If a literal starts there, the fault is at the first character
/// that doesn't belong to the literal.
#[cold]
#[inline(never)]
pub(super) fn no_value<'a>(source: Source<'a>, first: Byte<'a>, within: Option<Container>, children: u32) -> Fault {
    let (expected, name) = match (first.value(), within, children) {
        (b'n', _, _) => (Expected::Null, "null"),
        (b't', _, _) => (Expected::True, "true"),
        (b'f', _, _) => (Expected::False, "false"),
        (_, None, _) => (Expected::Value, ""),
        (_, Some(Container::Object), _) => (Expected::MemberValue, ""),
        (_, Some(Container::Array), 1) => (Expected::FirstItem, ""),
        (_, Some(Container::Array), _) => (Expected::Item, ""),
    };
    let start = source.offset(first.place());
    let same = (start..)
        .zip(name.bytes())
        .take_while(|&(offset, byte)| source.get(offset) == Some(byte))
        .count();
    source.unexpected_at(expected, start + same)
}

/// Returns the fault for `first`, which isn't a key although one has to start there, after `members` members.
#[cold]
#[inline(never)]
pub(super) fn no_key<'a>(source: Source<'a>, first: Byte<'a>, members: u32) -> Fault {
    let expected = if members == 0 { Expected::FirstKey } else { Expected::Key };
    source.unexpected(expected, first.place())
}

/// Returns the fault for `first`, which follows a value in `within` where only a comma or the end is allowed.
#[cold]
#[inline(never)]
fn no_end<'a>(source: Source<'a>, first: Byte<'a>, within: Option<Container>) -> Fault {
    let before = source.offset(first.place()).checked_sub(1).and_then(|before| source.get(before));
    let expected = match within {
        // A number that starts with any other digit takes all the digits that follow it. So this digit comes after a
        // zero that starts a number.
        _ if before == Some(b'0') && first.value().is_ascii_digit() => Expected::LoneZero,
        None => Expected::End,
        Some(Container::Array) => Expected::NextItem,
        Some(Container::Object) => Expected::NextMember,
    };
    source.unexpected(expected, first.place())
}
