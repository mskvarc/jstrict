//! The grammar of a number (RFC 8259 section 6).
//!
//! `number = [ minus ] int [ frac ] [ exp ]`, where `int` is a single zero or starts with another digit.
//!
//! [`parts`] follows it over any [`Cursor`], and [`end`] is for who only wants to know where the number ends. The parser has
//! a cursor for a text with zero bytes after it, which doesn't need a check. [`measure`] reads a text on its own.

#![expect(clippy::inline_always, reason = "the parser goes over most numbers in fewer steps than a call takes")]

use crate::scan;

/// A position in a text, which only moves forward.
pub(crate) trait Cursor: Copy {
    /// Returns the byte here, or 0 at the end of the text.
    fn byte(self) -> u8;

    /// Moves past the byte here, or stays at the end of the text.
    fn step(self) -> Self;

    /// Moves to the first position from here on that isn't a digit.
    fn skip_digits(self) -> Self;

    /// The same where many digits are likely, and where nobody waits for the position. Where it isn't the same function,
    /// it takes longer to find the end of a few of them.
    fn skip_many_digits(self) -> Self;
}

/// Where the parts of a number are.
#[cfg(feature = "serde")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Parts<C> {
    /// The first digit, which can have a minus sign before it.
    pub(crate) whole: C,
    /// The position after the digits before the point.
    pub(crate) whole_end: C,
    /// The first digit after the point. Without a point, it's the same as `whole_end`.
    pub(crate) fraction: C,
    /// The position after the digits after the point. Without a point, it's the same as `whole_end`.
    pub(crate) fraction_end: C,
    /// The position after the number. An exponent is between `fraction_end` and here.
    pub(crate) end: C,
}

/// Returns the position after the number that starts at `start`, or as an error the first position whose byte a number
/// can't have there.
///
/// A number ends where nothing more can belong to it, so `01` starts with the number `0`. If the text ends inside a
/// number, the fault is at the end of the text.
#[inline(always)]
pub(crate) fn end<C: Cursor>(start: C) -> Result<C, C> {
    end_by(start, C::skip_digits)
}

/// Does the same, where `skip` finds the end of the digits after the point.
#[inline(always)]
fn end_by<C: Cursor>(start: C, skip: impl Fn(C) -> C) -> Result<C, C> {
    let (_, whole_end) = whole(start)?;
    let (_, fraction_end) = fraction(whole_end, skip)?;
    exponent(fraction_end)
}

/// Returns the parts of the number that starts at `start`, or as an error the first position whose byte a number can't
/// have there.
#[cfg(feature = "serde")]
#[inline(always)]
pub(crate) fn parts<C: Cursor>(start: C) -> Result<Parts<C>, C> {
    let (whole, whole_end) = whole(start)?;
    let (fraction, fraction_end) = fraction(whole_end, C::skip_many_digits)?;
    Ok(Parts {
        whole,
        whole_end,
        fraction,
        fraction_end,
        end: exponent(fraction_end)?,
    })
}

/// Returns the first digit of the integer that starts at `start` and the position after its last one, or `None` if there's
/// something else, such as a number with a point or an exponent.
#[cfg(feature = "serde")]
#[inline(always)]
pub(crate) fn integer<C: Cursor>(start: C) -> Option<(C, C)> {
    whole(start).ok().filter(|(_, end)| !matches!(end.byte(), b'.' | b'e' | b'E'))
}

/// Returns the first digit of the number that starts at `start` and the position after the digits before the point.
#[inline(always)]
fn whole<C: Cursor>(start: C) -> Result<(C, C), C> {
    let whole = if start.byte() == b'-' { start.step() } else { start };
    let end = if whole.byte() == b'0' { whole.step() } else { digits(whole)? };
    Ok((whole, end))
}

/// Returns the first digit after the point that can be at `whole_end` and the position after the last one, which `skip` finds.
/// Without a point, both are `whole_end`.
#[inline(always)]
fn fraction<C: Cursor>(whole_end: C, skip: impl Fn(C) -> C) -> Result<(C, C), C> {
    if whole_end.byte() != b'.' {
        return Ok((whole_end, whole_end));
    }
    let start = whole_end.step();
    if start.byte().is_ascii_digit() {
        Ok((start, skip(start)))
    } else {
        Err(start)
    }
}

/// Returns the position after the exponent that can be at `fraction_end`.
#[inline(always)]
fn exponent<C: Cursor>(fraction_end: C) -> Result<C, C> {
    if !matches!(fraction_end.byte(), b'e' | b'E') {
        return Ok(fraction_end);
    }
    let sign = fraction_end.step();
    digits(if let b'+' | b'-' = sign.byte() { sign.step() } else { sign })
}

/// Returns the position after the digits at `start`. There has to be at least one.
#[inline(always)]
fn digits<C: Cursor>(start: C) -> Result<C, C> {
    if start.byte().is_ascii_digit() { Ok(start.skip_digits()) } else { Err(start) }
}

/// Returns the length of the number at the start of `text`, or as an error the offset of the first byte that a number
/// can't have there.
pub(super) fn measure(text: &[u8]) -> Result<usize, usize> {
    let offset = |rest: &[u8]| text.len() - rest.len();
    end_by(text, Cursor::skip_many_digits).map(offset).map_err(offset)
}

/// The cursor is the rest of a text.
impl Cursor for &[u8] {
    #[inline]
    fn byte(self) -> u8 {
        self.first().copied().unwrap_or(0)
    }

    #[inline]
    fn step(self) -> Self {
        self.get(1..).unwrap_or_default()
    }

    #[inline]
    fn skip_digits(self) -> Self {
        let mut rest = self;
        while let Some((word, behind)) = rest.split_first_chunk() {
            let count = scan::digits(*word);
            if count < word.len() {
                return rest.get(count..).unwrap_or_default();
            }
            rest = behind;
        }
        let count = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
        rest.get(count..).unwrap_or_default()
    }

    #[inline]
    fn skip_many_digits(self) -> Self {
        self.skip_digits()
    }
}

#[cfg(test)]
mod tests {
    use crate::number::grammar::measure;
    use alloc::format;

    #[test]
    fn the_numbers_of_the_rfc_are_measured_to_their_last_byte() {
        // RFC 8259 section 6.
        let section_6 = ["1E400", "3.141592653589793238462643383279"];
        // RFC 8259 section 13.
        let section_13 = [
            "800",
            "600",
            "125",
            "100",
            "116",
            "943",
            "234",
            "38793",
            "37.7668",
            "-122.3959",
            "37.371991",
            "-122.026020",
            "42",
        ];
        for number in section_6.iter().chain(&section_13) {
            assert_eq!(measure(number.as_bytes()), Ok(number.len()), "{number}");
        }
    }

    #[test]
    fn every_part_of_a_number_is_measured_to_its_last_byte() {
        for number in ["0", "-0", "7", "10", "0.0", "-0.10", "0e0", "0E+01", "1.5e-07", "9007199254740993"] {
            assert_eq!(measure(number.as_bytes()), Ok(number.len()), "{number}");
        }
    }

    /// Digits are read eight at a time.
    #[test]
    fn digits_of_any_number_are_measured_to_the_last_one() {
        for count in 1..=40 {
            let digits = "7".repeat(count);
            assert_eq!(measure(digits.as_bytes()), Ok(count));
            assert_eq!(
                measure(format!("-{digits}.{digits}e-{digits}]12345678").as_bytes()),
                Ok(3 * count + 4),
                "{count}"
            );
            assert_eq!(measure(format!("0.{digits}e]12345678").as_bytes()), Err(count + 3), "{count}");
        }
    }

    #[test]
    fn a_number_ends_before_what_cannot_belong_to_it() {
        for (text, end) in [("01", 1), ("-00", 2), ("1]", 1), ("1.5.2", 3), ("1e5e5", 3), ("1 ", 1), ("0x10", 1), ("12é", 2)] {
            assert_eq!(measure(text.as_bytes()), Ok(end), "{text}");
        }
    }

    #[test]
    fn a_fault_is_at_the_first_byte_that_cannot_be_there() {
        for (text, fault) in [
            ("", 0),
            ("-", 1),
            ("+1", 0),
            (".5", 0),
            ("-.5", 1),
            ("1.", 2),
            ("1.e5", 2),
            ("1e", 2),
            ("1e+", 3),
            ("1.5E-x", 5),
            ("--1", 1),
            ("-a", 1),
            ("NaN", 0),
            ("١", 0),
        ] {
            assert_eq!(measure(text.as_bytes()), Err(fault), "{text}");
        }
    }
}
