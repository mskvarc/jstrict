//! Numbers as text.
//!
//! [`Number`] is the text of a JSON number as written, and [`NumberBuf`] owns one. `grammar` decides what counts as a
//! number. `integer` and `float` convert the text to Rust numbers and back, and `float_text` writes the text of a
//! float. `parts` takes a text apart, `normal` is its value regardless of the spelling, and `equality` compares and
//! hashes by that.

mod buf;
mod decimal;
mod equality;
mod error;
pub(crate) mod float;
pub(crate) mod float_text;
pub(crate) mod grammar;
mod integer;
pub(crate) mod measured;
pub(crate) mod nearest;
pub(crate) mod normal;
mod parts;

pub(crate) use crate::number::float::push_nearest_double;
pub use crate::number::{
    buf::NumberBuf,
    error::{InvalidNumber, NonFinite},
    parts::NumberParts,
};

use alloc::borrow::ToOwned;
use core::{fmt, ptr};

/// The text of a JSON number, exactly as written.
///
/// `Number` is to [`NumberBuf`] what `str` is to `String`, so you always have it behind a reference. The text keeps
/// every digit, and it's only converted to a Rust number when you ask for it. You get one from a value, or from a text
/// with [`parse`](Number::parse). If you need to keep a number while you change the value it came from, use
/// `number.to_owned()`, because `clone` only copies the reference.
///
/// - [`to_i64`](Number::to_i64), [`to_u64`](Number::to_u64), [`to_i128`](Number::to_i128) and
///   [`to_u128`](Number::to_u128) look at the value and not at the spelling, so `1e3` is 1000 and `1.0` is 1. They
///   return `None` if the number doesn't fit the type.
/// - [`to_f64`](Number::to_f64) and [`to_f32`](Number::to_f32) return a float only if its own shortest text is the same
///   number. That rules out most integers above 2^53 and 2^24, even many that the float holds exactly.
/// - [`to_f64_rounded`](Number::to_f64_rounded) and [`to_f32_rounded`](Number::to_f32_rounded) return the nearest
///   float.
/// - `TryFrom` converts to every Rust number type, or returns a [`ShapeError`](crate::ShapeError) that names the
///   number. `u16::try_from(number)?` reads a port, and `u16::try_from(&number)?` does the same for a [`NumberBuf`].
///   `f64` and `f32` round to the nearest float, and integers are never rounded.
/// - [`parts`](Number::parts) returns the minus, the integer, the fraction and the exponent as written, for a decimal
///   type or a rule about digits.
///
/// `==` and `Hash` use the exact value (RFC 6902 section 4.6). So `1.0` equals `1`, and two long numbers are only equal
/// if every digit agrees. To compare the spelling, use [`as_str`](Number::as_str). Numbers aren't ordered, because JSON
/// values have no order.
///
/// `Display` and `Debug` write the text. Width, fill and alignment work as for an integer. Precision has no effect, so
/// no digit is ever cut off.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse("0.1000000000000000000000000000000000000001")?;
/// if let Some(number) = doc.root().as_number() {
///     assert_eq!(
///         number.as_str(),
///         "0.1000000000000000000000000000000000000001"
///     );
///     assert_eq!(number.to_f64(), None);
///     assert_eq!(number.to_f64_rounded(), Some(0.1));
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[repr(transparent)]
pub struct Number {
    /// A number as RFC 8259 section 6 defines it, so it's ASCII and not empty.
    text: str,
}

impl Number {
    /// The number `text`, which the grammar of RFC 8259 section 6 has to have accepted already.
    pub(crate) fn from_text(text: &str) -> &Number {
        debug_assert_eq!(grammar::measure(text.as_bytes()), Ok(text.len()), "{text:?} is no number");
        let raw: *const Number = ptr::from_ref(text) as *const Number;
        #[expect(unsafe_code, reason = "a `&str` becomes a `&Number` of the same text")]
        // SAFETY: `Number` is `repr(transparent)` over `str`, so `raw` has the layout, the length and the lifetime of
        // `text`. It's up to the caller that the text is a number, and no unsafe code relies on it.
        let number = unsafe { &*raw };
        number
    }

    /// Checks the text of a number and borrows it.
    ///
    /// Use it to look at a number that you have as text, such as a parameter of a query or a column of a database. It
    /// allocates nothing, whatever the length of the number. To keep the number, use `text.parse::<NumberBuf>()`, which
    /// accepts the same texts and copies them.
    ///
    /// ```
    /// use jstrict::{InvalidNumber, Number};
    ///
    /// /// Whether a price has two decimal places at most.
    /// fn is_in_cents(price: &str) -> Result<bool, InvalidNumber> {
    ///     let parts = Number::parse(price)?.parts();
    ///     Ok(parts.exponent().is_none() && parts.fraction().is_none_or(|digits| digits.len() <= 2))
    /// }
    ///
    /// assert!(is_in_cents("10.50")?);
    /// assert!(!is_in_cents("10.505")?);
    /// assert!(is_in_cents("10,50").is_err());
    /// # Ok::<(), InvalidNumber>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The text isn't a number as RFC 8259 section 6 defines it. That includes a text with whitespace around the
    /// number, one that starts with `+`, and one with a zero in front, such as `01`.
    pub fn parse(text: &str) -> Result<&Number, InvalidNumber> {
        match grammar::measure(text.as_bytes()) {
            Ok(end) if end == text.len() => Ok(Number::from_text(text)),
            Ok(offset) | Err(offset) => Err(InvalidNumber::new(offset)),
        }
    }

    /// Returns the text as written.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// let price: NumberBuf = "10.50".parse()?;
    /// assert_eq!(price.as_str(), "10.50");
    /// # Ok::<(), jstrict::InvalidNumber>(())
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.as_str().trim_start_matches('-');
        f.pad_integral(digits.len() == self.as_str().len(), "", digits)
    }
}

impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl ToOwned for Number {
    type Owned = NumberBuf;

    fn to_owned(&self) -> NumberBuf {
        NumberBuf::from_text(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use crate::number::NumberBuf;
    use alloc::format;

    #[test]
    fn a_number_is_padded_like_an_integer_and_never_cut() {
        let number = NumberBuf::from(-123_456);
        assert_eq!(format!("{number} {number:?}"), "-123456 -123456");
        assert_eq!(format!("{number:.3}"), "-123456");
        assert_eq!(format!("[{number:9}] [{number:<9}] [{number:09}]"), "[  -123456] [-123456  ] [-00123456]");
    }
}
