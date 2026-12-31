//! The parts that a number is written with.
//!
//! This is the one place that takes the text of a number apart. [`Normal`](crate::number::normal::Normal) starts from
//! these parts and finds the value.

use crate::number::{Number, normal::Sign};

/// The parts of a number as written: its minus, integer, fraction and exponent (RFC 8259 section 6).
///
/// You get them with [`Number::parts`]. They're the spelling and not the value, so `1.50` and `15e-1` have different
/// parts although the numbers are equal. The only thing they don't tell is whether the exponent has an `e` or an `E`.
///
/// With them you can turn a number into a decimal type or check how many digits it has, without taking its text apart
/// yourself.
///
/// ```
/// use jstrict::{Number, NumberBuf};
///
/// /// The number of digits after the point, once the zeros at the end are gone. `None` if there's an exponent.
/// fn decimal_places(number: &Number) -> Option<usize> {
///     let parts = number.parts();
///     if parts.exponent().is_some() {
///         return None;
///     }
///     let fraction = parts.fraction().unwrap_or("");
///     Some(fraction.trim_end_matches('0').len())
/// }
///
/// assert_eq!(decimal_places(&"12.50".parse::<NumberBuf>()?), Some(1));
/// assert_eq!(decimal_places(&"1250e-2".parse::<NumberBuf>()?), None);
/// # Ok::<(), jstrict::InvalidNumber>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct NumberParts<'a> {
    /// The sign, which is `Minus` for a `-0` too.
    pub(super) sign: Sign,
    /// The digits before the point.
    integer: &'a str,
    /// The digits after the point, if there's one.
    fraction: Option<&'a str>,
    /// What's after the `e` or `E`, if there's one.
    exponent: Option<&'a str>,
}

impl<'a> NumberParts<'a> {
    /// Whether the number is written with a minus. That's also the case for `-0`.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert!("-0.0".parse::<NumberBuf>()?.parts().has_minus());
    /// assert!(!"1e-7".parse::<NumberBuf>()?.parts().has_minus());
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn has_minus(self) -> bool {
        self.sign == Sign::Minus
    }

    /// Returns the digits before the point, without the minus.
    ///
    /// There's always at least one. The first one is only a zero if it's the only one.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!("-120.5".parse::<NumberBuf>()?.parts().integer(), "120");
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn integer(self) -> &'a str {
        self.integer
    }

    /// Returns the digits after the point, or `None` if there's no point.
    ///
    /// There's always at least one digit after a point. Zeros at the end are kept.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// assert_eq!("10.50".parse::<NumberBuf>()?.parts().fraction(), Some("50"));
    /// assert_eq!("1050e-2".parse::<NumberBuf>()?.parts().fraction(), None);
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn fraction(self) -> Option<&'a str> {
        self.fraction
    }

    /// Returns the exponent, which is everything after the `e` or `E`, or `None` if there isn't one.
    ///
    /// It has at least one digit, and can have a `+` or a `-` and any number of zeros before them. `parse::<i64>()`
    /// reads it. RFC 8259 doesn't limit an exponent, so that only fails if it's out of range for an `i64`.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// let number: NumberBuf = "2.5E+07".parse()?;
    /// let exponent = number.parts().exponent();
    /// assert_eq!(exponent, Some("+07"));
    /// assert_eq!(exponent.and_then(|text| text.parse::<i64>().ok()), Some(7));
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn exponent(self) -> Option<&'a str> {
        self.exponent
    }
}

impl Number {
    /// Returns the minus, the integer, the fraction and the exponent that the number is written with.
    ///
    /// This looks at the spelling and not at the value. It goes through the text once and doesn't allocate.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// let number: NumberBuf = "-12.50e3".parse()?;
    /// let parts = number.parts();
    /// assert!(parts.has_minus());
    /// assert_eq!(parts.integer(), "12");
    /// assert_eq!(parts.fraction(), Some("50"));
    /// assert_eq!(parts.exponent(), Some("3"));
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn parts(&self) -> NumberParts<'_> {
        let (sign, unsigned) = Sign::split(self.as_str());
        let (integer, rest) = split_digits(unsigned);
        let (fraction, rest) = match rest.strip_prefix('.').map(split_digits) {
            Some((fraction, rest)) => (Some(fraction), rest),
            None => (None, rest),
        };
        NumberParts {
            sign,
            integer,
            fraction,
            exponent: rest.strip_prefix(['e', 'E']),
        }
    }
}

/// Splits `text` after the digits that it starts with. If there's nothing after them, the second part is empty.
fn split_digits(text: &str) -> (&str, &str) {
    let end = text.bytes().position(|byte| !byte.is_ascii_digit());
    end.and_then(|end| text.split_at_checked(end)).unwrap_or((text, ""))
}
