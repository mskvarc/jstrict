//! The significant digits of a number, which can have a point between them.

use core::hash::{Hash, Hasher};

/// Decimal digits. Neither the first nor the last one is a zero.
///
/// `1.5` and `15` have the same digits, so `==` and `Hash` ignore where the point is.
#[derive(Debug)]
pub(super) struct Digits<'a> {
    /// The digits before the point.
    whole: &'a str,
    /// The digits after the point.
    fraction: &'a str,
}

impl<'a> Digits<'a> {
    /// Returns the significant digits of a number and the position of its point. `whole` has the digits before the
    /// point and `fraction` the ones after it. The position is the number of digits before the point, or minus the
    /// number of zeros between the point and the first digit.
    pub(super) fn of(whole: &'a str, fraction: &'a str) -> (Digits<'a>, isize) {
        let whole = whole.trim_start_matches('0');
        let fraction = fraction.trim_end_matches('0');
        if whole.is_empty() {
            let digits = fraction.trim_start_matches('0');
            let zeros = fraction.len() - digits.len();
            return (Digits { whole, fraction: digits }, -zeros.cast_signed());
        }
        let point = whole.len().cast_signed();
        let whole = if fraction.is_empty() { whole.trim_end_matches('0') } else { whole };
        (Digits { whole, fraction }, point)
    }

    /// Returns the number of digits.
    pub(super) fn len(&self) -> usize {
        self.whole.len() + self.fraction.len()
    }

    /// Whether there are no digits, which is only the case for zero.
    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the digits as text, in two parts.
    pub(super) fn parts(&self) -> [&'a str; 2] {
        [self.whole, self.fraction]
    }

    /// Returns the value of each digit.
    fn values(&self) -> impl Iterator<Item = u8> {
        self.whole.bytes().chain(self.fraction.bytes()).map(|digit| digit - b'0')
    }

    /// Returns the integer that has these digits, or `None` if it's out of range for a `u128`.
    pub(super) fn to_u128(&self) -> Option<u128> {
        self.values()
            .try_fold(0_u128, |integer, digit| integer.checked_mul(10)?.checked_add(digit.into()))
    }
}

impl PartialEq for Digits<'_> {
    fn eq(&self, other: &Digits<'_>) -> bool {
        if self.whole.len() == other.whole.len() {
            self.parts() == other.parts()
        } else {
            self.len() == other.len() && self.values().eq(other.values())
        }
    }
}

impl Eq for Digits<'_> {}

/// Hashes the digits in groups as large as a `u64` can hold. The two parts can't be hashed as text, because a hasher
/// may tell `write(b"15")` from `write(b"1")` followed by `write(b"5")`.
impl Hash for Digits<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        /// Every number with this many digits fits into a `u64`.
        const GROUP: usize = 19;
        let (mut group, mut length) = (0, 0);
        self.values().for_each(|digit| {
            if length == GROUP {
                state.write_u64(group);
                (group, length) = (0, 0);
            }
            group = group * 10 + u64::from(digit);
            length += 1;
        });
        state.write_u64(group);
        state.write_usize(self.len());
    }
}
