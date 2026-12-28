//! A number the way another format gets it.
//!
//! No other format accepts the text of a number, so it gets a Rust number with exactly the same value. If there isn't
//! one, that's an error. It never gets a number that is only close.

use crate::{
    message::ShownNumber,
    number::{Number, measured::ShortInteger},
};
use core::fmt;

/// An integer whose text is only digits, after a minus sign if it's negative. Formatting the integer gives you the same
/// text again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlainInteger {
    /// Zero or more.
    U64(u64),
    /// Below zero.
    I64(i64),
    /// Above the range of a `u64`.
    U128(u128),
    /// Below the range of an `i64`.
    I128(i128),
}

impl PlainInteger {
    /// Whether it's one of the 64-bit types.
    pub(super) fn has_64_bits(self) -> bool {
        match self {
            PlainInteger::U64(_) | PlainInteger::I64(_) => true,
            PlainInteger::U128(_) | PlainInteger::I128(_) => false,
        }
    }

    /// Returns the integer if `number` is written with up to 19 digits and nothing else but a sign. `-0` is 0.
    #[inline]
    pub(super) fn of_short(number: &Number) -> Option<PlainInteger> {
        number.to_short_integer().map(PlainInteger::from)
    }

    /// Returns the integer, or `None` if `number` has a fraction or an exponent, is `-0`, or needs more than 128 bits.
    pub(super) fn of(number: &Number) -> Option<PlainInteger> {
        let text = number.as_str();
        // No integer type can hold a zero with a sign.
        if text == "-0" {
            return None;
        }
        if let Some(short) = PlainInteger::of_short(number) {
            return Some(short);
        }
        if text.starts_with('-') {
            text.parse().map(PlainInteger::I64).or_else(|_| text.parse().map(PlainInteger::I128)).ok()
        } else {
            text.parse().map(PlainInteger::U64).or_else(|_| text.parse().map(PlainInteger::U128)).ok()
        }
    }
}

impl From<ShortInteger> for PlainInteger {
    #[inline]
    fn from(integer: ShortInteger) -> PlainInteger {
        match integer {
            ShortInteger::Unsigned(integer) => PlainInteger::U64(integer),
            ShortInteger::Negative(integer) => PlainInteger::I64(integer),
        }
    }
}

/// What another format gets or gives for a number that no Rust number stands for exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decimals {
    /// Nothing. It's an error.
    Exact,
    /// The nearest `f64`, because the caller has asked for it with [`Rounded`](crate::Rounded).
    Rounded,
}

/// The message for a number that no Rust number can represent.
#[derive(Debug)]
pub(super) struct NoPlainNumber<'a>(pub(super) &'a Number);

impl fmt::Display for NoPlainNumber<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the number {}, for which there is no exact f64 and no integer type",
            ShownNumber(self.0.as_str())
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        number::NumberBuf,
        serde::plain_number::PlainInteger::{self, I64, I128, U64, U128},
    };

    fn integer(text: &str) -> Option<PlainInteger> {
        PlainInteger::of(&text.parse::<NumberBuf>().unwrap())
    }

    #[test]
    fn digits_alone_are_an_integer_of_the_smaller_type_that_has_it() {
        assert_eq!(integer("0"), Some(U64(0)));
        assert_eq!(integer("18446744073709551615"), Some(U64(u64::MAX)));
        assert_eq!(integer("18446744073709551616"), Some(U128(18_446_744_073_709_551_616)));
        assert_eq!(integer("340282366920938463463374607431768211455"), Some(U128(u128::MAX)));
        assert_eq!(integer("-1"), Some(I64(-1)));
        assert_eq!(integer("-9223372036854775808"), Some(I64(i64::MIN)));
        assert_eq!(integer("-9223372036854775809"), Some(I128(-9_223_372_036_854_775_809)));
        assert_eq!(integer("-170141183460469231731687303715884105728"), Some(I128(i128::MIN)));
    }

    #[test]
    fn a_number_that_would_come_back_with_another_text_is_none() {
        for text in [
            "-0",
            "1.0",
            "1e3",
            "1E0",
            "340282366920938463463374607431768211456",
            "-170141183460469231731687303715884105729",
        ] {
            assert_eq!(integer(text), None, "{text}");
        }
    }
}
