//! The value of a number, no matter how it's spelled.
//!
//! Every number except zero can be written as `0.DIGITS * 10^EXPONENT` in exactly one way in which neither the first
//! nor the last digit is a zero. [`Normal`] is a number in that form, so two numbers are equal if their forms are. The
//! digits stay where they are in the text, and `digits` reads across the point between them. `exponent` holds a power
//! of ten of any length, because RFC 8259 section 6 doesn't limit it.
//!
//! Nothing here writes a number out, so `1e999999999` costs as much as `1e9`.

mod digits;
mod exponent;

use crate::number::{
    Number,
    normal::{digits::Digits, exponent::Exponent},
};

/// The sign of a number or of an exponent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Sign {
    /// Zero or above.
    Plus,
    /// Below zero, or a zero that's written with a minus.
    Minus,
}

impl Sign {
    /// Splits `text` into its sign and the rest. In RFC 8259 section 6, only an exponent can start with a `+`.
    pub(super) fn split(text: &str) -> (Sign, &str) {
        match text.strip_prefix('-') {
            Some(unsigned) => (Sign::Minus, unsigned),
            None => (Sign::Plus, text.strip_prefix('+').unwrap_or(text)),
        }
    }
}

/// A number as its sign, its significant digits and its power of ten.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) struct Normal<'a> {
    /// The sign. Zero always has `Plus`.
    sign: Sign,
    /// The digits after the point. Zero has none.
    digits: Digits<'a>,
    /// The power of ten. For zero it's 0.
    exponent: Exponent,
}

impl<'a> Normal<'a> {
    /// Returns the value of `number`.
    pub(super) fn of(number: &'a Number) -> Normal<'a> {
        let (sign, unsigned) = Sign::split(number.as_str());
        let (whole, rest) = split_digits(unsigned);
        let (fraction, rest) = rest.strip_prefix('.').map_or(("", rest), split_digits);
        let exponent = rest.trim_start_matches(['e', 'E']);
        let (digits, point) = Digits::of(whole, fraction);
        if digits.is_empty() {
            return Normal {
                sign: Sign::Plus,
                digits,
                exponent: Exponent::Short(0),
            };
        }
        Normal {
            sign,
            digits,
            exponent: Exponent::of(exponent, point),
        }
    }

    /// Returns the sign, which is `Plus` for zero.
    pub(super) fn sign(&self) -> Sign {
        self.sign
    }

    /// Returns the digits after the point, in two parts.
    pub(super) fn digits(&self) -> [&'a str; 2] {
        self.digits.parts()
    }

    /// Returns the power of ten. If an `isize` can't hold it, this is the closer end of the range of an `isize`.
    pub(super) fn exponent(&self) -> isize {
        self.exponent.saturated()
    }

    /// Returns the number without its sign, or `None` if it has a fraction or is out of range for a `u128`.
    pub(super) fn magnitude(&self) -> Option<u128> {
        let zeros = usize::try_from(self.exponent()).ok()?.checked_sub(self.digits.len())?;
        let power = 10_u128.checked_pow(zeros.try_into().ok()?)?;
        self.digits.to_u128()?.checked_mul(power)
    }
}

/// Splits `text` after the digits that it starts with. If there's nothing after them, the second part is empty.
fn split_digits(text: &str) -> (&str, &str) {
    let end = text.bytes().position(|byte| !byte.is_ascii_digit());
    end.and_then(|end| text.split_at_checked(end)).unwrap_or((text, ""))
}

/// Whether two numbers have the same value. Numbers with the same text always do.
pub(super) fn is_same_value(left: &Number, right: &Number) -> bool {
    left.as_str() == right.as_str() || Normal::of(left) == Normal::of(right)
}

#[cfg(test)]
mod tests;
