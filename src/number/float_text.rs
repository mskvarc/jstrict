//! Writes the text of a float: `Number::toString` of ECMA-262 for radix 10, which RFC 8785 section 3.2.2.3 asks for.
//!
//! zmij finds the shortest digits that read back as the same float, and among those the ones closest to it. The note
//! after the steps of ECMA-262 recommends that, and RFC 8785 requires it. The layout of zmij is the one of ECMAScript,
//! except in these cases:
//!
//! - A whole number ends with `.0`.
//! - Numbers from `1e13` on for an `f32`, and from `1e16` on for an `f64`, have an exponent. ECMAScript writes out
//!   every number below `1e21`.
//! - Numbers from `1e-6` to `1e-5` have an exponent, and ECMAScript writes them out.

use crate::number::NonFinite;
use alloc::{borrow::Cow, format, string::String};
use zmij::{Buffer, Float};

/// The largest exponent of a number that ECMAScript writes without one.
const LARGEST_WITHOUT_EXPONENT: usize = 20;

/// Returns the text of `float`. It's borrowed from `buffer` unless the number needs another layout.
///
/// Negative zero is `-0`, so that its sign isn't lost. ECMAScript writes `0`, and you get that from `float + 0.0`.
///
/// # Errors
///
/// Fails for infinity and NaN. JSON has no text for them, and zmij would write a wrong number.
pub(crate) fn text<F: Float + Into<f64>>(float: F, buffer: &mut Buffer) -> Result<Cow<'_, str>, NonFinite> {
    if !float.into().is_finite() {
        return Err(NonFinite::new());
    }
    let written = buffer.format_finite(float);
    Ok(match written.split_once('e') {
        Some((mantissa, exponent)) => without_exponent(mantissa, exponent).map_or(Cow::Borrowed(written), Cow::Owned),
        None => Cow::Borrowed(without_point_zero(written)),
    })
}

/// Returns the same text for a float that zmij writes without an exponent, and `None` for any other. Most floats don't
/// have one, and then nobody has to look for it.
#[inline]
pub(crate) fn text_without_exponent<F: Float + Into<f64>>(float: F, buffer: &mut Buffer) -> Option<&str> {
    // The f32 nearest to 1e13 is below 1e13 and has an exponent, so the range ends earlier for an f32.
    let end = if size_of::<F>() == size_of::<f32>() { 1e12 } else { 1e16 };
    let size = float.into().abs();
    ((1e-5..end).contains(&size) || size == 0.0).then(|| without_point_zero(buffer.format_finite(float)))
}

/// Returns the text without the `.0` that zmij puts at the end of a whole number.
#[inline]
fn without_point_zero(written: &str) -> &str {
    if written.ends_with(".0") { whole(written) } else { written }
}

/// Returns the text of a whole number without its `.0`.
///
/// A separate call turns this into a branch, which the CPU can predict. Otherwise the length of each text would have to
/// wait until its last bytes can be read back, and whatever is written after it would wait for the length.
#[inline(never)]
fn whole(written: &str) -> &str {
    written.strip_suffix(".0").unwrap_or(written)
}

/// Returns the number written out, or `None` if ECMAScript writes it with its exponent too.
fn without_exponent(mantissa: &str, exponent: &str) -> Option<String> {
    let digits = mantissa.trim_start_matches('-');
    let sign = if digits.len() < mantissa.len() { "-" } else { "" };
    let (first, rest) = digits.split_once('.').unwrap_or((digits, ""));
    if exponent == "-6" {
        return Some(format!("{sign}0.00000{first}{rest}"));
    }
    // Here a float with a positive exponent has fewer digits after the point than the exponent says, so it's whole.
    let places = exponent.parse::<usize>().ok().filter(|places| *places <= LARGEST_WITHOUT_EXPONENT)?;
    Some(format!("{sign}{first}{rest:0<places$}"))
}

#[cfg(test)]
mod tests {
    use crate::number::float_text::{text, text_without_exponent};
    use zmij::{Buffer, Float};

    /// Checks the text of each float and of the same float below zero.
    fn assert_texts<F: Float + Into<f64>>(floats: &[(F, F, &str)]) {
        let mut buffer = Buffer::new();
        for (float, negative, expected) in floats {
            assert_eq!(text(*float, &mut buffer).as_deref(), Ok(*expected));
            let below_zero = text(*negative, &mut buffer);
            assert_eq!(below_zero.as_deref().map(|text| text.strip_prefix('-')), Ok(Some(*expected)));
            for float in [*float, *negative] {
                let expected = text(float, &mut buffer).unwrap().into_owned();
                assert!(text_without_exponent(float, &mut buffer).is_none_or(|text| text == expected), "{expected}");
            }
        }
    }

    /// Lists each float with its negative.
    macro_rules! both_signs {
        ($($float:literal => $text:literal,)*) => {
            [$(($float, -$float, $text),)*]
        };
    }

    // The expected texts follow from the steps of Number::toString: digits alone below 1e21, a point from 1e-6 on, and an
    // exponent with its sign for every other number.

    #[test]
    fn a_double_has_an_exponent_only_from_1e21_on_and_below_1e_6() {
        assert_texts::<f64>(&both_signs! {
            0.0 => "0",
            1.0 => "1",
            0.5 => "0.5",
            1234.5 => "1234.5",
            1e15 => "1000000000000000",
            1e16 => "10000000000000000",
            1.2e16 => "12000000000000000",
            12_345_678_901_234_567_000.0 => "12345678901234567000",
            1.5e20 => "150000000000000000000",
            1e20 => "100000000000000000000",
            1e21 => "1e+21",
            1.5e21 => "1.5e+21",
            1e100 => "1e+100",
            1e-5 => "0.00001",
            1.2e-5 => "0.000012",
            1e-6 => "0.000001",
            1.2345e-6 => "0.0000012345",
            1e-7 => "1e-7",
            1.2e-7 => "1.2e-7",
            5e-324 => "5e-324",
        });
    }

    #[test]
    fn a_single_has_the_layout_of_a_double_and_its_own_digits() {
        assert_texts::<f32>(&both_signs! {
            0.0 => "0",
            0.1 => "0.1",
            16_777_216.0 => "16777216",
            1e12 => "1000000000000",
            1e13 => "10000000000000",
            1.25e13 => "12500000000000",
            1e16 => "10000000000000000",
            1e20 => "100000000000000000000",
            1e21 => "1e+21",
            1e-5 => "0.00001",
            1.5e-6 => "0.0000015",
            1e-7 => "1e-7",
            1e-45 => "1e-45",
        });
    }

    #[test]
    fn the_short_way_is_for_floats_that_are_written_out() {
        let mut buffer = Buffer::new();
        for (float, expected) in [(0.0, "0"), (-0.0, "-0"), (1e-5, "0.00001"), (-21.5, "-21.5"), (1e15, "1000000000000000")] {
            assert_eq!(text_without_exponent(float, &mut buffer), Some(expected));
        }
        for float in [1e-6, 1e16, f64::MAX, f64::NAN, f64::INFINITY] {
            assert_eq!(text_without_exponent(float, &mut buffer), None);
        }
        assert_eq!(text_without_exponent(1e13_f32, &mut buffer), None);
    }

    #[test]
    fn infinity_and_nan_have_no_text() {
        for float in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            assert!(text(float, &mut Buffer::new()).is_err());
        }
        for float in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert!(text(float, &mut Buffer::new()).is_err());
        }
    }
}
