//! The grammar of a number (RFC 8259 section 6).
//!
//! `number = [ minus ] int [ frac ] [ exp ]`, where `int` is a single zero or starts with another digit.
//!
//! [`end`] follows it over any [`Cursor`]. The parser has a cursor for a text with zero bytes after it, which doesn't
//! need a check. [`measure`] reads a text on its own.

use crate::scan;

/// A position in a text, which only moves forward.
pub(crate) trait Cursor: Copy {
    /// Returns the byte here, or 0 at the end of the text.
    fn byte(self) -> u8;

    /// Moves past the byte here, or stays at the end of the text.
    fn step(self) -> Self;

    /// Moves to the first position from here on that isn't a digit.
    fn skip_digits(self) -> Self;
}

/// Returns the position after the number that starts at `start`, or as an error the first position whose byte a number
/// can't have there.
///
/// A number ends where nothing more can belong to it, so `01` starts with the number `0`. If the text ends inside a
/// number, the fault is at the end of the text.
#[inline]
pub(crate) fn end<C: Cursor>(start: C) -> Result<C, C> {
    let int = if start.byte() == b'-' { start.step() } else { start };
    let mut end = if int.byte() == b'0' { int.step() } else { digits(int)? };
    if end.byte() == b'.' {
        end = digits(end.step())?;
    }
    if let b'e' | b'E' = end.byte() {
        let sign = end.step();
        end = digits(if let b'+' | b'-' = sign.byte() { sign.step() } else { sign })?;
    }
    Ok(end)
}

/// Returns the position after the digits at `start`. There has to be at least one.
#[inline]
fn digits<C: Cursor>(start: C) -> Result<C, C> {
    if start.byte().is_ascii_digit() { Ok(start.skip_digits()) } else { Err(start) }
}

/// Returns the length of the number at the start of `text`, or as an error the offset of the first byte that a number
/// can't have there.
pub(super) fn measure(text: &[u8]) -> Result<usize, usize> {
    let offset = |rest: &[u8]| text.len() - rest.len();
    end(text).map(offset).map_err(offset)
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
