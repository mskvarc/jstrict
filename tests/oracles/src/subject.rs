//! What the test suites judge.
//!
//! [`SUBJECT`] is the one place that says who stands there for each thing that jstrict does. No test names a crate for
//! that, so whatever is put here meets every suite and every fuzz target.

use std::iter::once;

use ::jstrict::NumberBuf;

use crate::{
    event::Reading,
    parsers::{PARSERS, Parser, jstrict},
    reference::{Fault, Limits},
};

/// Everything that the suites have an answer for.
#[derive(Clone, Copy, Debug)]
pub struct Subject {
    /// Reading a text and writing it again.
    pub parser: Parser,
    /// Reading a text within limits, or the first fault that the grammar or one of them finds.
    pub read_within: fn(&[u8], Limits) -> Result<Reading, Fault>,
    /// The canonical form of RFC 8785. `None` if the text is refused or its value has no such form.
    pub canonical: fn(&[u8]) -> Option<String>,
    /// Whether two texts hold equal values by RFC 6902 section 4.6. `None` if one of them is refused.
    pub equal: fn(&[u8], &[u8]) -> Option<bool>,
    /// The double nearest to a number. `None` if the text is no JSON number, or past the range of a double.
    pub read_double: fn(&str) -> Option<f64>,
    /// The single nearest to a number, like [`Subject::read_double`].
    pub read_single: fn(&str) -> Option<f32>,
    /// The text of a double by `Number::toString` of ECMA-262. `None` for an infinity and a NaN.
    pub write_double: fn(f64) -> Option<String>,
    /// The text of a single, which is as short as that type allows.
    pub write_single: fn(f32) -> Option<String>,
}

/// The one that every suite judges.
///
/// jstrict writes negative zero as `-0`, where `Number::toString` has `0`, so that one float gets its sign taken off by
/// adding zero.
pub const SUBJECT: Subject = Subject {
    parser: jstrict::PARSER,
    read_within: jstrict::read_within,
    canonical: jstrict::canonical,
    equal: jstrict::equal,
    read_double: |text| text.parse::<NumberBuf>().ok()?.to_f64_rounded(),
    read_single: |text| text.parse::<NumberBuf>().ok()?.to_f32_rounded(),
    write_double: |value| NumberBuf::try_from(value + 0.0).ok().map(|number| number.as_str().to_owned()),
    write_single: |value| NumberBuf::try_from(value + 0.0).ok().map(|number| number.as_str().to_owned()),
};

/// The parser of [`SUBJECT`], and every other one of [`PARSERS`].
pub fn every_parser() -> impl Iterator<Item = Parser> {
    let others = PARSERS.iter().copied().filter(|parser| parser.name != SUBJECT.parser.name);
    once(SUBJECT.parser).chain(others)
}

#[cfg(test)]
mod tests;
