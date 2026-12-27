//! A power of ten of any length.

use crate::number::normal::Sign;
use alloc::{string::ToString, vec::Vec};
use core::iter::repeat;

/// An integer. It's `Short` whenever that can hold it, so two integers are equal if their variants are.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) enum Exponent {
    /// An integer that fits into an `isize`.
    Short(isize),
    /// Any other integer.
    Long {
        /// Its sign.
        sign: Sign,
        /// Its digits, last one first. Its leading digit isn't zero.
        reversed: Vec<u8>,
    },
}

impl Exponent {
    /// Returns the sum of `point` and the exponent `written`, which is empty if the number doesn't have one.
    ///
    /// `point` counts the digits or the zeros of a text, so it's never `isize::MIN`.
    pub(super) fn of(written: &str, point: isize) -> Exponent {
        let short = if written.is_empty() { Some(0) } else { written.parse::<isize>().ok() };
        match short.and_then(|short| short.checked_add(point)) {
            Some(sum) => Exponent::Short(sum),
            None => Exponent::of_long(written, point),
        }
    }

    /// Returns the same sum when `written` or the sum may not fit into an `isize`.
    ///
    /// If the two have different signs, `written` is the one that doesn't fit, so it decides the sign of the sum.
    fn of_long(written: &str, point: isize) -> Exponent {
        let (sign, written) = Sign::split(written);
        let point_sign = if point < 0 { Sign::Minus } else { Sign::Plus };
        let point_digits = point.unsigned_abs().to_string();
        let reversed = if sign == point_sign {
            add(written, &point_digits)
        } else {
            subtract(written, &point_digits)
        };
        match to_isize(sign, &reversed) {
            Some(sum) => Exponent::Short(sum),
            None => Exponent::Long { sign, reversed },
        }
    }

    /// Returns the integer. If an `isize` can't hold it, this is the closer end of the range of an `isize`.
    pub(super) fn saturated(&self) -> isize {
        match self {
            Exponent::Short(short) => *short,
            Exponent::Long { sign: Sign::Minus, .. } => isize::MIN,
            Exponent::Long { sign: Sign::Plus, .. } => isize::MAX,
        }
    }
}

/// Returns the digits of `left + right`, last one first.
fn add(left: &str, right: &str) -> Vec<u8> {
    add_with_carry(left, right, 0, |digit| digit)
}

/// Returns the digits of `left - right`, last one first. `right` must not be the larger one.
///
/// This adds the complement of `right`: `left + (99…9 - right) + 1`. The carry past the first digit is dropped.
fn subtract(left: &str, right: &str) -> Vec<u8> {
    add_with_carry(left, right, 1, |digit| 9 - digit)
}

/// Adds two numbers the way it's done on paper, starting with their last digits. `of_right` changes each digit of
/// `right`.
fn add_with_carry(left: &str, right: &str, mut carry: u8, of_right: fn(u8) -> u8) -> Vec<u8> {
    // The sum has at most one digit more than the longer number.
    let length = left.len().max(right.len()) + 1;
    let mut sum: Vec<u8> = reversed_digits(left)
        .zip(reversed_digits(right))
        .take(length)
        .map(|(left, right)| {
            let digit = left + of_right(right) + carry;
            carry = digit / 10;
            digit % 10
        })
        .collect();
    while sum.pop_if(|digit| *digit == 0).is_some() {}
    sum
}

/// Returns the digits of a number from the last one on. After the first one it continues with the zeros before it,
/// which never end.
fn reversed_digits(text: &str) -> impl Iterator<Item = u8> {
    text.bytes().rev().map(|digit| digit - b'0').chain(repeat(0))
}

/// Returns the integer with this sign and these digits, last one first, if it fits into an `isize`.
fn to_isize(sign: Sign, reversed: &[u8]) -> Option<isize> {
    reversed.iter().rev().try_fold(0_isize, |integer, &digit| {
        let shifted = integer.checked_mul(10)?;
        match sign {
            Sign::Plus => shifted.checked_add(digit.into()),
            Sign::Minus => shifted.checked_sub(digit.into()),
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::number::normal::{Sign, exponent::Exponent};
    use alloc::{format, string::ToString};

    /// The exponent with the value of an `i128`, from its decimal text.
    fn expected(sum: i128) -> Exponent {
        isize::try_from(sum).map_or_else(
            |_| Exponent::Long {
                sign: if sum < 0 { Sign::Minus } else { Sign::Plus },
                reversed: sum.unsigned_abs().to_string().bytes().rev().map(|digit| digit - b'0').collect(),
            },
            Exponent::Short,
        )
    }

    #[test]
    fn a_sum_is_exact_on_both_sides_of_the_range_of_an_isize() {
        let ends = [0, isize::MIN as i128, isize::MAX as i128, -(10_i128.pow(30)), 10_i128.pow(30)];
        let points = [0, 1, -1, 10, -10, 12_345, -12_345, isize::MAX, -isize::MAX];
        for written in ends.iter().flat_map(|end| [-11, -1, 0, 1, 11].map(|step| end + step)) {
            for point in points {
                let sum = expected(written + point as i128);
                assert_eq!(Exponent::of(&written.to_string(), point), sum, "{written} + {point}");
                let sign = if written < 0 { '-' } else { '+' };
                let long = format!("{sign}{:050}", written.unsigned_abs());
                assert_eq!(Exponent::of(&long, point), sum, "{long} + {point}");
            }
        }
        assert_eq!(Exponent::of("", 7), Exponent::Short(7));
    }

    #[test]
    fn a_long_exponent_saturates_on_its_side() {
        let nines = "9".repeat(40);
        assert_eq!(Exponent::of(&nines, 1).saturated(), isize::MAX);
        assert_eq!(Exponent::of(&format!("-{nines}"), 1).saturated(), isize::MIN);
        assert_eq!(Exponent::of("-5", 1).saturated(), -4);
    }
}
