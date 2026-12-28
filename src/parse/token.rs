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
        escape::{Decode, Nobody, Unescaped},
        expected::Expected,
        fault::Stopped,
        source::{Byte, Place, Source, whitespace::Turn},
    },
    scan::level::Level,
};
use alloc::string::String;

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
pub(crate) enum Literal {
    /// `null`.
    Null,
    /// `false`.
    False,
    /// `true`.
    True,
}

/// What comes after a value in a container.
#[derive(Clone, Copy)]
pub(super) enum Behind<'a> {
    /// A comma. This is the first byte of the token after it.
    Next(Byte<'a>),
    /// The closing bracket of the container.
    Closed(Byte<'a>),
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

    /// Like [`token`](Tokens::token), where the token can have a line of its own. `turn` is the level of that line,
    /// compared with the last one.
    #[inline(always)]
    pub(super) fn token_on_line(self, place: Place<'a>, turn: Turn) -> Byte<'a> {
        place.token_on_line(turn, self.source.lines())
    }

    /// Returns the end of a string that's a value, where `quote` is its opening quotation mark. That's its closing one
    /// or, if something else comes first, the backslash of an escape or the byte that can't be in a string.
    #[cfg(feature = "serde")]
    #[inline(always)]
    pub(super) fn string_end(self, quote: Byte<'a>) -> Byte<'a> {
        self.string_place(quote).byte()
    }

    /// Returns the place of what [`Tokens::string_end`] returns.
    #[inline(always)]
    pub(super) fn string_place(self, quote: Byte<'a>) -> Place<'a> {
        quote.behind().string_end(self.level)
    }

    /// Like [`Tokens::string_end`], for a key, whose length is easy to predict.
    #[inline(always)]
    pub(super) fn key_end(self, quote: Byte<'a>) -> Byte<'a> {
        self.key_place(quote).byte()
    }

    /// Returns the place of what [`Tokens::key_end`] returns.
    #[inline(always)]
    pub(super) fn key_place(self, quote: Byte<'a>) -> Place<'a> {
        quote.behind().key_end(self.level)
    }

    /// Decodes a string with an escape, and appends it to `text`. `quote` is its opening quotation mark, and `stop` is
    /// what [`Tokens::string_end`] has returned for it. Returns the place after its closing quotation mark.
    #[expect(unsafe_code, reason = "a part of a text has no type of its own")]
    #[cold]
    #[inline(never)]
    pub(super) fn unescape(self, quote: Byte<'a>, stop: Byte<'a>, text: &mut String) -> Result<Place<'a>, Stopped> {
        let start = self.source.between(quote.behind(), stop.place());
        // SAFETY: the text is UTF-8. The part starts after a quotation mark and ends before a stop, and neither of them is
        // ever a part of another character.
        let Ok(receiver) = (unsafe { Unescaped::new(text, start) }) else {
            return Err(self.source.no_memory(self.source.offset(stop.place())));
        };
        self.level.run(Decode {
            source: self.source,
            stop,
            receiver,
        })
    }

    /// Reads the rest of a string with an escape like [`Tokens::unescape`], if nobody needs the text.
    #[cold]
    #[inline(never)]
    pub(super) fn skip_escapes(self, stop: Byte<'a>) -> Result<Place<'a>, Stopped> {
        self.level.run(Decode {
            source: self.source,
            stop,
            receiver: Nobody,
        })
    }

    /// Reads the colon after a key that ends at `place`. Returns the first byte of the value.
    #[inline(always)]
    pub(super) fn colon(self, place: Place<'a>) -> Result<Byte<'a>, Stopped> {
        let colon = self.token(place);
        if colon.value() != b':' {
            return Err(self.source.stop_at(Expected::Colon, colon.place()));
        }
        Ok(colon.behind().value_behind_colon())
    }

    /// Returns the place after the number that starts with `first`.
    #[inline(always)]
    pub(super) fn number_end(self, first: Byte<'a>) -> Result<Place<'a>, Stopped> {
        match grammar::end(first) {
            Ok(end) => Ok(end.place()),
            Err(fault) => Err(self.source.stop_at(Expected::Digit, fault.place())),
        }
    }

    /// Reads what follows the value of a member that ends at `place`.
    ///
    /// In a text without spaces that's nearly always a comma and the quotation mark of the next key, so one comparison
    /// looks for both.
    #[inline(always)]
    pub(super) fn behind_member(self, place: Place<'a>) -> Result<Behind<'a>, Stopped> {
        if let Some(quote) = place.quote_behind_comma() {
            return Ok(Behind::Next(quote));
        }
        self.behind_value(place, Container::Object)
    }

    /// Reads what follows an item of an array that ends at `place`.
    #[inline(always)]
    pub(super) fn behind_item(self, place: Place<'a>) -> Result<Behind<'a>, Stopped> {
        self.behind_value(place, Container::Array)
    }

    /// Reads what follows a value in `container` that ends at `place`. A comma nearly always comes right behind the value,
    /// so that's looked for before any whitespace.
    #[inline(always)]
    fn behind_value(self, place: Place<'a>, container: Container) -> Result<Behind<'a>, Stopped> {
        if let Some(next) = place.token_behind_comma_on_line(self.source.lines()) {
            return Ok(Behind::Next(next));
        }
        let token = self.token_on_line(place, Turn::Out);
        let bracket = match container {
            Container::Array => b']',
            Container::Object => b'}',
        };
        if token.value() == bracket {
            Ok(Behind::Closed(token))
        } else if token.value() == b',' {
            Ok(Behind::Next(self.token_on_line(token.behind(), Turn::Same)))
        } else {
            Err(no_end(self.source, token, Some(container)))
        }
    }

    /// Checks that nothing follows the value of the text, where `token` is the first byte of the token after it.
    #[inline(always)]
    pub(super) fn end(self, token: Byte<'a>) -> Result<(), Stopped> {
        if token.value() == 0 && self.source.is_end(token.place()) {
            Ok(())
        } else {
            Err(no_end(self.source, token, None))
        }
    }
}

/// Returns the literal that starts with `first`, and the place after it, or `None` if it's none of the three.
#[inline(always)]
pub(super) fn literal(first: Byte<'_>) -> Option<(Literal, Place<'_>)> {
    let place = first.place();
    if let Some(behind) = place.behind_name(b"true") {
        Some((Literal::True, behind))
    } else if let Some(behind) = place.behind_name(b"null") {
        Some((Literal::Null, behind))
    } else {
        place.behind_name(b"false").map(|behind| (Literal::False, behind))
    }
}

/// Stops at `first`, which can't start a value although one has to start there. It's directly in `within`,
/// which has `children` children including this one. If a literal starts there, the fault is at the first character
/// that doesn't belong to the literal.
#[cold]
#[inline(never)]
pub(super) fn no_value<'a>(source: Source<'a>, first: Byte<'a>, within: Option<Container>, children: u32) -> Stopped {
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
    source.stop(source.unexpected_at(expected, start + same))
}

/// Stops at `first`, which isn't a key although one has to start there, after `members` members.
#[cold]
#[inline(never)]
pub(super) fn no_key<'a>(source: Source<'a>, first: Byte<'a>, members: u32) -> Stopped {
    let expected = if members == 0 { Expected::FirstKey } else { Expected::Key };
    source.stop_at(expected, first.place())
}

/// Stops at `first`, which follows a value in `within` where only a comma or the end is allowed.
#[cold]
#[inline(never)]
fn no_end<'a>(source: Source<'a>, first: Byte<'a>, within: Option<Container>) -> Stopped {
    let before = source.offset(first.place()).checked_sub(1).and_then(|before| source.get(before));
    let expected = match within {
        // A number that starts with any other digit takes all the digits that follow it. So this digit comes after a
        // zero that starts a number.
        _ if before == Some(b'0') && first.value().is_ascii_digit() => Expected::LoneZero,
        None => Expected::End,
        Some(Container::Array) => Expected::NextItem,
        Some(Container::Object) => Expected::NextMember,
    };
    source.stop_at(expected, first.place())
}
