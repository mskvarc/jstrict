//! Reads the number at a place of a text.
//!
//! The next value starts where a number ends, so the CPU can only get ahead of the text while the place stays in a register.
//! That's why these functions take a place and return the one behind the number.

#![expect(clippy::inline_always, reason = "every number goes through these, and what they return has to stay in registers")]

use crate::{
    number::{
        Number,
        float::Nearest,
        grammar::{self, Parts},
        measured::{self, Measured, exponent_of},
        normal::Sign,
    },
    parse::source::{Byte, Place, Source},
    scan::digits::{eight_digits, first_digits},
};
use core::str;

/// Returns the float nearest to the number that starts at `first`, and the place behind the number. Returns `None` if there's
/// something else or if the number is past the range of the type.
#[inline(never)]
pub(super) fn float<'a, F: Nearest>(source: Source<'a>, first: Byte<'a>) -> Option<(F, Place<'a>)> {
    let parts = grammar::parts(first).ok()?;
    let float = measured(source, first, &parts)
        .and_then(F::of_measured)
        .or_else(|| F::nearest_to(text(source, first, parts.end)?))?;
    Some((float, parts.end.place()))
}

/// Returns the integer that starts at `first` without its sign, and the place behind it. Returns `None` if there's something
/// else or if the integer has more than 19 digits.
///
/// This is a call and doesn't depend on the type, so that what's left of an item is small enough to become a part of the loop
/// over a list. Both results fit into registers.
#[inline(never)]
pub(super) fn magnitude<'a>(source: Source<'a>, first: Byte<'a>) -> Option<(u64, Place<'a>)> {
    let (whole, end) = grammar::integer(first)?;
    let (whole, end) = (whole.place(), end.place());
    let count = source.offset(end) - source.offset(whole);
    let magnitude = if count <= 8 {
        eight_digits(first_digits(whole.word(), count))
    } else {
        measured::magnitude(whole.word(), source.between(whole, end))?
    };
    Some((magnitude, end))
}

/// Returns the number that starts at `first`, and the first byte behind it. Returns `None` if there's something else.
#[inline(never)]
pub(super) fn number<'a>(source: Source<'a>, first: Byte<'a>) -> Option<(&'a Number, Byte<'a>)> {
    let end = grammar::end(first).ok()?;
    Some((text(source, first, end)?, end))
}

/// Returns the number that the grammar has found from `first` to `end`.
#[inline]
fn text<'a>(source: Source<'a>, first: Byte<'a>, end: Byte<'a>) -> Option<&'a Number> {
    str::from_utf8(source.between(first.place(), end.place())).ok().map(Number::from_text)
}

/// Returns the sign of a number with these first byte and first digit.
#[inline(always)]
fn sign(first: Byte<'_>, whole: Byte<'_>) -> Sign {
    if first.place() == whole.place() { Sign::Plus } else { Sign::Minus }
}

/// Returns what the grammar has found out about the number that starts at `first`, or `None` if its exponent is long.
#[inline(always)]
fn measured<'a>(source: Source<'a>, first: Byte<'a>, parts: &Parts<Byte<'a>>) -> Option<Measured<'a>> {
    let length = |start: Byte<'a>, end: Byte<'a>| source.offset(end.place()) - source.offset(start.place());
    let has_exponent = parts.end.place() != parts.fraction_end.place();
    Some(Measured {
        sign: sign(first, parts.whole),
        up_to_the_end: source.between(source.start(), parts.fraction_end.place()),
        head: parts.whole.place().word(),
        whole: length(parts.whole, parts.whole_end),
        fraction: length(parts.fraction, parts.fraction_end),
        exponent: if has_exponent {
            exponent_of(source.between(parts.fraction_end.place(), parts.end.place()))?
        } else {
            0
        },
    })
}
