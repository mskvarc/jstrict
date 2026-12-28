//! Conversions from and to Rust integers.
//!
//! The `TryFrom` impls that read an integer are in `value_ref::conversion`, because they fail with a
//! [`ShapeError`](crate::ShapeError), and that error holds a number itself.

use crate::number::{
    Number,
    NumberBuf,
    decimal::Decimal,
    measured::{ShortInteger, Spelling},
    normal::{Normal, Sign},
};
use itoa::Buffer;

impl Number {
    /// Returns the number as an `i64`, or `None` if it has a fraction or is out of range.
    ///
    /// This looks at the value and not at the spelling.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!("-1.2e1".parse::<NumberBuf>()?.to_i64(), Some(-12));
    /// assert_eq!("1.5".parse::<NumberBuf>()?.to_i64(), None);
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn to_i64(&self) -> Option<i64> {
        match Spelling::of(self) {
            Spelling::Integer(ShortInteger::Unsigned(integer)) => integer.try_into().ok(),
            Spelling::Integer(ShortInteger::Negative(integer)) => Some(integer),
            Spelling::Fraction => None,
            Spelling::Other => self.other_to_i64(),
        }
    }

    /// The same for a number that has a point, an exponent or many digits.
    #[inline(never)]
    fn other_to_i64(&self) -> Option<i64> {
        match Decimal::of_short(self) {
            Some(decimal) => decimal.to_i64(),
            None => self.as_str().parse().ok().or_else(|| self.to_i128()?.try_into().ok()),
        }
    }

    /// Returns the number if it's written with up to 19 digits and nothing else but a sign. `-0` is 0.
    #[cfg(feature = "serde")]
    #[inline]
    pub(crate) fn to_short_integer(&self) -> Option<ShortInteger> {
        match Spelling::of(self) {
            Spelling::Integer(integer) => Some(integer),
            Spelling::Fraction | Spelling::Other => None,
        }
    }

    /// Returns the number as a `u64`, or `None` if it has a fraction or is out of range.
    ///
    /// This looks at the value and not at the spelling, so `-0` is 0.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!("1e3".parse::<NumberBuf>()?.to_u64(), Some(1000));
    /// assert_eq!("-1".parse::<NumberBuf>()?.to_u64(), None);
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn to_u64(&self) -> Option<u64> {
        match Spelling::of(self) {
            Spelling::Integer(ShortInteger::Unsigned(integer)) => Some(integer),
            Spelling::Integer(ShortInteger::Negative(_)) | Spelling::Fraction => None,
            Spelling::Other => self.other_to_u64(),
        }
    }

    /// The same for a number that has a point, an exponent or many digits.
    #[inline(never)]
    fn other_to_u64(&self) -> Option<u64> {
        match Decimal::of_short(self) {
            Some(decimal) => decimal.to_u64(),
            None => self.as_str().parse().ok().or_else(|| self.to_u128()?.try_into().ok()),
        }
    }

    /// Returns the number as an `i128`, or `None` if it has a fraction or is out of range.
    ///
    /// This looks at the value and not at the spelling.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// let id: NumberBuf = "-18446744073709551617".parse()?;
    /// assert_eq!(id.to_i128(), Some(-18_446_744_073_709_551_617));
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn to_i128(&self) -> Option<i128> {
        let normal = Normal::of(self);
        let magnitude = normal.magnitude()?;
        match normal.sign() {
            Sign::Plus => magnitude.try_into().ok(),
            Sign::Minus => 0_i128.checked_sub_unsigned(magnitude),
        }
    }

    /// Returns the number as a `u128`, or `None` if it has a fraction or is out of range.
    ///
    /// This looks at the value and not at the spelling, so `-0` is 0.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// let id: NumberBuf = "18446744073709551617".parse()?;
    /// assert_eq!(id.to_u128(), Some(18_446_744_073_709_551_617));
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn to_u128(&self) -> Option<u128> {
        let normal = Normal::of(self);
        match normal.sign() {
            Sign::Plus => normal.magnitude(),
            Sign::Minus => None,
        }
    }
}

/// `From` for each integer type.
macro_rules! from_integers {
    ($($integer:ty)*) => {$(
        impl From<$integer> for NumberBuf {
            fn from(number: $integer) -> NumberBuf {
                NumberBuf::from_text(Buffer::new().format(number))
            }
        }
    )*};
}

from_integers!(i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);

#[cfg(test)]
mod tests {
    use crate::number::NumberBuf;

    #[test]
    fn an_integer_becomes_its_decimal_digits() {
        assert_eq!(NumberBuf::from(0).as_str(), "0");
        assert_eq!(NumberBuf::from(i64::MIN).as_str(), "-9223372036854775808");
        assert_eq!(NumberBuf::from(u128::MAX).as_str(), "340282366920938463463374607431768211455");
    }
}
