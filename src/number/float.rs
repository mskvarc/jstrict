//! Conversions from and to Rust floats.
//!
//! The `TryFrom` impls that read a float are in `value_ref::conversion`, because they fail with a
//! [`ShapeError`](crate::ShapeError), and that error holds a number itself.

use crate::number::{
    NonFinite,
    Number,
    NumberBuf,
    decimal::{Decimal, Digits},
    float_text,
    measured::{Measured, decimal_in_a_word},
    nearest::Binary,
    normal::{Normal, Sign, is_same_value},
};
use alloc::string::{String, ToString};
use core::str::FromStr;
use zmij::{Buffer, Float};

/// The longest text that is passed to the standard library as it is.
///
/// The standard library ignores the rest of an exponent after the digit that takes it to 65,536 or more. What remains
/// still gives infinity or zero, as the whole exponent would, unless the text has so many digits or zeros that they
/// balance it out.
const LONGEST_AS_WRITTEN: usize = 0x8000;

/// The length from which on a number without a sign has the bytes that [`Measured::decimal_at_once`] loads.
const LONG: usize = 16;

/// From this exponent on, `0.DIGITS` is past the range of an `f64`. With the same exponent below zero, the number is
/// nearest to zero.
const PAST_THE_RANGE: isize = 400;

impl Number {
    /// Returns the number as an `f64`, or `None` if no `f64` represents it.
    ///
    /// A float represents the number that its own shortest text spells. So `0.1` and `1e30` have one, and a number with
    /// more digits than an `f64` can tell apart doesn't.
    ///
    /// **This rules out most integers above 2^53,** and from 2^55 on even most of those that an `f64` holds exactly.
    /// 2^60 is `1152921504606846976`, but the shortest text of that float is `1152921504606847000`, which is a
    /// different number. For these, [`to_f64_rounded`](Number::to_f64_rounded) returns the float, and
    /// [`to_i64`](Number::to_i64) and [`to_i128`](Number::to_i128) the integer itself.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!("0.10".parse::<NumberBuf>()?.to_f64(), Some(0.1));
    /// assert_eq!("9007199254740993".parse::<NumberBuf>()?.to_f64(), None);
    ///
    /// let id: NumberBuf = "1152921504606846976".parse()?;
    /// assert_eq!(id.to_f64(), None);
    /// assert_eq!(id.to_f64_rounded(), Some(1_152_921_504_606_846_976.0));
    /// assert_eq!(id.to_i64(), Some(1_152_921_504_606_846_976));
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn to_f64(&self) -> Option<f64> {
        let float = self.to_f64_rounded()?;
        let is_exact = float.is_normal() && has_at_most(self, f64::DIGITS) || is_named_by(float, self);
        is_exact.then_some(float)
    }

    /// Returns the number as an `f32`, or `None` if no `f32` represents it.
    ///
    /// A float represents the number that its own shortest text spells, as for [`to_f64`](Number::to_f64). This rules
    /// out most integers above 2^24, and from 2^26 on even most of those that an `f32` holds exactly. 2^27 is
    /// `134217728`, but the shortest text of that float is `134217730`. For these, use
    /// [`to_f32_rounded`](Number::to_f32_rounded).
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!("0.1".parse::<NumberBuf>()?.to_f32(), Some(0.1));
    /// assert_eq!("0.123456789".parse::<NumberBuf>()?.to_f32(), None);
    /// assert_eq!("134217728".parse::<NumberBuf>()?.to_f32(), None);
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn to_f32(&self) -> Option<f32> {
        let float = self.to_f32_rounded()?;
        let is_exact = float.is_normal() && has_at_most(self, f32::DIGITS) || is_named_by(float, self);
        is_exact.then_some(float)
    }

    /// Returns the `f64` nearest to the number, or `None` if the number is past the range of the type.
    ///
    /// This rounds. A tie goes to the float whose last bit is 0, as in IEEE 754. A number too small for the type
    /// becomes a zero that keeps the sign.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!(
    ///     "9007199254740993".parse::<NumberBuf>()?.to_f64_rounded(),
    ///     Some(9_007_199_254_740_992.0)
    /// );
    /// assert_eq!("1e400".parse::<NumberBuf>()?.to_f64_rounded(), None);
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn to_f64_rounded(&self) -> Option<f64> {
        nearest(self).filter(|float: &f64| float.is_finite())
    }

    /// Returns the `f32` nearest to the number, or `None` if the number is past the range of the type.
    ///
    /// This rounds the way [`to_f64_rounded`](Number::to_f64_rounded) does. It rounds once, straight from the text and
    /// not through an `f64`.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!(
    ///     "0.123456789".parse::<NumberBuf>()?.to_f32_rounded(),
    ///     Some(0.123_456_79)
    /// );
    /// assert_eq!("1e39".parse::<NumberBuf>()?.to_f32_rounded(), None);
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn to_f32_rounded(&self) -> Option<f32> {
        nearest(self).filter(|float: &f32| float.is_finite())
    }
}

/// A float type that a number can be rounded to.
#[cfg(feature = "serde")]
pub(crate) trait Nearest: Binary {
    /// Returns the float nearest to `number`, or `None` if the number is past the range of the type.
    fn nearest_to(number: &Number) -> Option<Self>;

    /// Whether it's neither infinite nor NaN.
    fn is_finite(self) -> bool;

    /// Returns the same for a number as short as [`Decimal::of_short`] wants it. For any other one this is `None` too.
    #[inline]
    fn of_measured(number: Measured<'_>) -> Option<Self> {
        number.decimal_at_once().map(Decimal::nearest).filter(|float: &Self| float.is_finite())
    }
}

#[cfg(feature = "serde")]
impl Nearest for f64 {
    fn nearest_to(number: &Number) -> Option<f64> {
        number.to_f64_rounded()
    }

    #[inline]
    fn is_finite(self) -> bool {
        self.is_finite()
    }
}

#[cfg(feature = "serde")]
impl Nearest for f32 {
    fn nearest_to(number: &Number) -> Option<f32> {
        number.to_f32_rounded()
    }

    #[inline]
    fn is_finite(self) -> bool {
        self.is_finite()
    }
}

/// The float nearest to `number`, which is infinite if the number is past the range of the type.
#[inline]
fn nearest<F: Binary + FromStr + PartialEq>(number: &Number) -> Option<F> {
    let text = number.as_str().as_bytes();
    if text.len() >= LONG {
        return nearest_to_long(number);
    }
    if let Some(decimal) = decimal_in_a_word(text) {
        return Some(decimal.nearest());
    }
    match Decimal::of_short(number) {
        Some(decimal) => Some(decimal.nearest()),
        None => nearest_to_any(number),
    }
}

/// The float nearest to a `number` with at least [`LONG`] bytes. One load takes all its digits behind the point.
#[inline(never)]
fn nearest_to_long<F: Binary + FromStr + PartialEq>(number: &Number) -> Option<F> {
    match Measured::of(number.as_str().as_bytes()).and_then(Measured::decimal_of_long) {
        Some(decimal) => Some(decimal.nearest()),
        None => nearest_to_any(number),
    }
}

/// The float nearest to a `number` of any length.
///
/// Most of those that no shorter way takes are integers, such as a time in milliseconds. Any other number is between two
/// decimals of 19 digits. If both have the same nearest float, that's the one. The standard library decides the rest.
#[inline(never)]
fn nearest_to_any<F: Binary + FromStr + PartialEq>(number: &Number) -> Option<F> {
    if let Some(decimal) = Decimal::of_integer(number) {
        return Some(decimal.nearest());
    }
    if let Some((decimal, digits)) = Decimal::of_any(number) {
        let float: F = decimal.nearest();
        if digits == Digits::All || float == decimal.next().nearest() {
            return Some(float);
        }
    }
    let text = number.as_str();
    if text.len() <= LONGEST_AS_WRITTEN {
        text.parse().ok()
    } else {
        with_short_exponent(number).parse().ok()
    }
}

/// Another text of the same number, with a short exponent whatever that has to balance.
fn with_short_exponent(number: &Number) -> String {
    // `Normal` has no sign for zero, but a float does.
    let sign = match Sign::split(number.as_str()) {
        (Sign::Plus, _) => "",
        (Sign::Minus, _) => "-",
    };
    let normal = Normal::of(number);
    let [whole, fraction] = normal.digits();
    let exponent = normal.exponent().clamp(-PAST_THE_RANGE, PAST_THE_RANGE);
    [sign, "0.", whole, fraction, "0e", &exponent.to_string()].concat()
}

/// Whether `number` has at most `digits` digits, judging by the length of its text.
///
/// A normal float is the nearest one to only a single number of up to `DIGITS` digits, where `DIGITS` is that of the
/// float type. So its shortest text has the value of the number that was read, and there's no need to write the text to
/// find out.
fn has_at_most(number: &Number, digits: u32) -> bool {
    u32::try_from(number.as_str().len()).is_ok_and(|length| length <= digits)
}

/// Whether the shortest text of `float` has the value of `number`. The float has to be finite.
fn is_named_by<F: Float>(float: F, number: &Number) -> bool {
    let mut buffer = Buffer::new();
    let shortest = Number::from_text(buffer.format_finite(float));
    let short = Decimal::of_short(shortest).zip(Decimal::of_short(number));
    let is_same = short.and_then(|(shortest, number)| shortest.is_same_value(number));
    is_same.unwrap_or_else(|| is_same_value(shortest, number))
}

/// Appends the text that ECMAScript writes for the `f64` nearest to `number`, which is `0` for a zero of either sign
/// (RFC 8785 section 3.2.2.3). Returns `None` and leaves `text` alone if the number is past the range of an `f64`.
pub(crate) fn push_nearest_double(number: &Number, text: &mut String) -> Option<()> {
    let written = number.as_str();
    // An integer with so few digits is a double, and its text is the one ECMAScript writes for it.
    if has_at_most(number, f64::DIGITS) && written.bytes().all(|byte| byte.is_ascii_digit()) {
        text.push_str(written);
        return Some(());
    }
    let double = number.to_f64_rounded()?;
    // Adding zero to a negative zero removes the sign, and doesn't change any other number.
    text.push_str(&float_text::text(double + 0.0, &mut Buffer::new()).ok()?);
    Some(())
}

/// The number that represents `float`.
fn shortest<F: Float + Into<f64>>(float: F) -> Result<NumberBuf, NonFinite> {
    let mut buffer = Buffer::new();
    if let Some(text) = float_text::text_without_exponent(float, &mut buffer) {
        return Ok(NumberBuf::from_text(text));
    }
    float_text::text(float, &mut buffer).map(|text| NumberBuf::from_text(&text))
}

impl TryFrom<f64> for NumberBuf {
    type Error = NonFinite;

    fn try_from(number: f64) -> Result<NumberBuf, NonFinite> {
        shortest(number)
    }
}

impl TryFrom<f32> for NumberBuf {
    type Error = NonFinite;

    fn try_from(number: f32) -> Result<NumberBuf, NonFinite> {
        shortest(number)
    }
}

#[cfg(test)]
mod tests {
    use crate::number::NumberBuf;

    #[test]
    fn infinity_and_nan_have_no_number() {
        for float in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            assert!(NumberBuf::try_from(float).is_err());
        }
        for float in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert!(NumberBuf::try_from(float).is_err());
        }
    }
}
