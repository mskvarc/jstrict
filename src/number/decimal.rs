//! A number as an integer times a power of ten.
//!
//! [`Decimal::of_short`] takes the digits of a number from both ends of its text, eight at a time and without a loop, as
//! `measured` explains. That's enough for most numbers. [`Decimal::of_any`] goes through a number byte by byte.

#![expect(
    clippy::inline_always,
    reason = "a decimal has to stay in registers, and most of its time would go into a call that returns it"
)]

use crate::number::{
    Number,
    measured::{Measured, ShortInteger, Spelling},
    nearest::{Binary, nearest},
    normal::Sign,
};

/// Any integer with this many digits fits into 64 bits.
pub(super) const DIGITS: usize = 19;

/// The powers of ten that fit into 64 bits.
pub(super) const POWERS: [u64; DIGITS + 1] = {
    let mut powers = [1; DIGITS + 1];
    let mut power = 1;
    let mut rest: &mut [u64] = &mut powers;
    while let Some((slot, higher)) = rest.split_first_mut() {
        *slot = power;
        // The product after the last power isn't used.
        power = power.wrapping_mul(10);
        rest = higher;
    }
    powers
};

/// The number `significand * 10^exponent` with a sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decimal {
    /// The sign, also for zero.
    pub(super) sign: Sign,
    /// The digits without the point.
    pub(super) significand: u64,
    /// The power of ten.
    pub(super) exponent: i64,
}

impl Decimal {
    /// Returns `number`, or `None` if it has too many digits for this.
    #[inline(always)]
    pub(super) fn of_short(number: &Number) -> Option<Decimal> {
        Measured::of(number.as_str().as_bytes())?.decimal()
    }

    /// Returns `number` if it's an integer of up to 19 digits, written with nothing else but a sign. Returns `None` for a
    /// zero, whose sign gets lost here.
    #[inline]
    pub(super) fn of_integer(number: &Number) -> Option<Decimal> {
        let (sign, significand) = match Spelling::of(number) {
            Spelling::Integer(ShortInteger::Unsigned(integer)) => (Sign::Plus, integer),
            Spelling::Integer(ShortInteger::Negative(integer)) => (Sign::Minus, integer.unsigned_abs()),
            Spelling::Fraction | Spelling::Other => return None,
        };
        let decimal = Decimal {
            sign,
            significand,
            exponent: 0,
        };
        Some(decimal).filter(|decimal| decimal.significand != 0)
    }

    /// Returns `number` with only its first 19 significant digits, and whether there are others that aren't zero. Returns
    /// `None` if the exponent has too many digits.
    pub(super) fn of_any(number: &Number) -> Option<(Decimal, Digits)> {
        let (sign, unsigned) = Sign::split(number.as_str());
        let (digits, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
        let (mut significand, mut count, mut left_out) = (0, 0, Digits::All);
        let mut exponent = i64::from(exponent.parse::<i32>().ok()?);
        let mut behind_the_point = 0;
        for byte in digits.bytes() {
            if byte == b'.' {
                behind_the_point = 1;
            } else if count < DIGITS {
                significand = significand * 10 + u64::from(byte - b'0');
                count += usize::from(significand != 0);
                exponent -= behind_the_point;
            } else {
                exponent += 1 - behind_the_point;
                if byte != b'0' {
                    left_out = Digits::First;
                }
            }
        }
        Some((Decimal { sign, significand, exponent }, left_out))
    }

    /// Returns the nearest float, which is infinite if the number is past the range of the type.
    #[inline(always)]
    pub(super) fn nearest<F: Binary>(self) -> F {
        nearest(self.sign, self.significand, self.exponent)
    }

    /// Returns the number as an `i64`, or `None` if it has a fraction or is out of range.
    pub(super) fn to_i64(self) -> Option<i64> {
        let magnitude = self.magnitude()?;
        match self.sign {
            Sign::Plus => magnitude.try_into().ok(),
            Sign::Minus => 0_i64.checked_sub_unsigned(magnitude),
        }
    }

    /// Returns the number as a `u64`, or `None` if it has a fraction or is out of range.
    pub(super) fn to_u64(self) -> Option<u64> {
        self.magnitude().filter(|magnitude| self.sign == Sign::Plus || *magnitude == 0)
    }

    /// Returns the number without its sign, or `None` if it has a fraction or is out of range.
    fn magnitude(self) -> Option<u64> {
        if self.significand == 0 {
            return Some(0);
        }
        // A larger power is more than 64 bits hold, and a number of 19 digits is less than one times a smaller one.
        let power = *POWERS.get(usize::try_from(self.exponent.unsigned_abs()).ok()?)?;
        if self.exponent >= 0 {
            self.significand.checked_mul(power)
        } else {
            self.significand.is_multiple_of(power).then(|| self.significand / power)
        }
    }

    /// Whether both have the same value, or `None` if their powers of ten are too far apart to say. A zero has no sign here.
    pub(super) fn is_same_value(self, other: Decimal) -> Option<bool> {
        let (fine, coarse) = if self.exponent <= other.exponent { (self, other) } else { (other, self) };
        let power = usize::try_from(coarse.exponent - fine.exponent).ok().and_then(|steps| POWERS.get(steps));
        // If this doesn't fit into 64 bits, it isn't what fits into them.
        let is_same = coarse.significand.checked_mul(*power?) == Some(fine.significand);
        Some(is_same && (self.sign == other.sign || fine.significand == 0))
    }

    /// Returns the number with the last digit of the significand one higher. The significand has at most 19 digits.
    pub(super) fn next(self) -> Decimal {
        let significand = self.significand + 1;
        Decimal { significand, ..self }
    }
}

/// Which digits of a number a [`Decimal`] has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Digits {
    /// All of them, or all but some zeros at the end.
    All,
    /// The first ones. The number is above the decimal and below the [next](Decimal::next) one.
    First,
}

#[cfg(test)]
mod tests {
    use crate::number::{
        Number,
        decimal::{Decimal, Digits},
    };
    use alloc::{format, string::String};

    /// What each way makes of `text`, where the first one can say that the text is too long for it.
    fn both(text: &str) -> (Option<Decimal>, Option<Decimal>) {
        let number = Number::from_text(text);
        let any = Decimal::of_any(number).filter(|(_, digits)| *digits == Digits::All);
        (Decimal::of_short(number), any.map(|(decimal, _)| decimal))
    }

    /// The first `length` of many digits, none of which is like its neighbours.
    fn some_digits(length: usize) -> String {
        "9172836450918273645".chars().cycle().take(length).collect()
    }

    /// Every number of digits before and after the point, with and without a sign and an exponent. The short way has to
    /// find the same digits as the long one, or say that there are too many.
    #[test]
    fn both_ways_find_the_same_digits() {
        for whole in (1..=20).step_by(if cfg!(miri) { 5 } else { 1 }) {
            for fraction in (0..=20).step_by(if cfg!(miri) { 5 } else { 1 }) {
                for sign in ["", "-"] {
                    for exponent in ["", "e5", "E-7", "e+12", "e-300", "e0000005", "e00000000000000000000005"] {
                        let point = if fraction == 0 { "" } else { "." };
                        let text = format!("{sign}{}{point}{}{exponent}", some_digits(whole), some_digits(fraction));
                        let (short, any) = both(&text);
                        assert!(short.is_none() || short == any, "{text}: {short:?} {any:?}");
                        let is_short = whole <= 7 && whole + fraction <= 19 && exponent.len() <= 8;
                        assert_eq!(short.is_some(), is_short, "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_integer_is_a_decimal_without_a_power() {
        for length in 1..=20 {
            for sign in ["", "-"] {
                let text = format!("{sign}{}", some_digits(length));
                let fits = length <= 18 || length == 19 && text.parse::<i64>().is_ok() || length == 19 && sign.is_empty();
                assert_eq!(Decimal::of_integer(Number::from_text(&text)), both(&text).1.filter(|_| fits), "{text}");
            }
        }
        for text in ["0", "-0", "1.5", "100000000.0", "1e9", "123456789012345678901234567890"] {
            assert_eq!(Decimal::of_integer(Number::from_text(text)), None, "{text}");
        }
    }

    #[test]
    fn a_number_that_is_too_long_keeps_its_first_digits() {
        let decimal = |text: &str| Decimal::of_any(Number::from_text(text)).unwrap();
        let (first, digits) = decimal("-1234567890.12345678901e5");
        assert_eq!(digits, Digits::First);
        assert_eq!(first, both("-1234567890.123456789e5").1.unwrap());
        assert_eq!(first.next(), both("-1234567890.123456790e5").1.unwrap());
        // Zeros in front don't count, and neither do those at the end.
        assert_eq!(decimal("0.00000000001234567890123456789").1, Digits::All);
        assert_eq!(decimal("1234567890123456789000.000"), (both("1234567890123456789e3").1.unwrap(), Digits::All));
        assert_eq!(Decimal::of_any(Number::from_text("1e99999999999")), None);
    }

    #[test]
    fn a_decimal_is_an_integer_if_nothing_is_behind_the_point() {
        let integers = |text: &str| both(text).0.map(|decimal| (decimal.to_i64(), decimal.to_u64())).unwrap();
        assert_eq!(integers("120.00"), (Some(120), Some(120)));
        assert_eq!(integers("-1.5e1"), (Some(-15), None));
        assert_eq!((integers("-0.0"), integers("0e-300")), ((Some(0), Some(0)), (Some(0), Some(0))));
        assert_eq!(integers("1.8e19"), (None, Some(18_000_000_000_000_000_000)));
        assert_eq!(
            (integers("1.9e19"), integers("1e20"), integers("1.25"), integers("1e-20")),
            ((None, None), (None, None), (None, None), (None, None))
        );
    }

    #[test]
    fn two_decimals_with_one_value_are_the_same() {
        let is_same = |left: &str, right: &str| both(left).0.unwrap().is_same_value(both(right).0.unwrap());
        for (left, right) in [
            ("1.50", "1.5"),
            ("-100", "-1e2"),
            ("0.0", "-0"),
            ("0", "0.0000000000000000"),
            ("1e16", "1.0000000000000000e16"),
        ] {
            assert_eq!((is_same(left, right), is_same(right, left)), (Some(true), Some(true)), "{left} and {right}");
        }
        for (left, right) in [("1.5", "-1.5"), ("1.5", "1.51"), ("15", "1.5"), ("999999.9999999999999e13", "0.0000000000001")] {
            assert_ne!(is_same(left, right), Some(true), "{left} and {right}");
        }
        assert_eq!(is_same("1e20", "1"), None);
    }
}
