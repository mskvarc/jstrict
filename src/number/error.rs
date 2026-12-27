//! What isn't a JSON number: a text, or a float.

use crate::message::write_debug;
use core::{error, fmt};

/// The text isn't a JSON number as RFC 8259 section 6 defines it.
///
/// ```
/// use jstrict::NumberBuf;
///
/// if let Err(error) = "1.x".parse::<NumberBuf>() {
///     assert_eq!(error.offset(), 2);
/// }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct InvalidNumber {
    /// The offset of the first byte that can't be there, or the length of a text that ends too early.
    offset: usize,
}

impl InvalidNumber {
    /// The text is wrong from byte `offset` on.
    pub(crate) const fn new(offset: usize) -> InvalidNumber {
        InvalidNumber { offset }
    }

    /// Returns the byte offset of the first character that a number can't have there, or the length of the text if it
    /// ends too early.
    ///
    /// ```
    /// use jstrict::NumberBuf;
    ///
    /// let offset = |text: &str| text.parse::<NumberBuf>().map_err(|error| error.offset());
    /// assert_eq!(offset("01"), Err(1));
    /// assert_eq!(offset("-"), Err(1));
    /// ```
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for InvalidNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the text is not a JSON number from byte {offset} on", offset = self.offset)
    }
}

impl fmt::Debug for InvalidNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_debug(f, format_args!("InvalidNumber"), self)
    }
}

impl error::Error for InvalidNumber {}

/// The float is infinite or NaN, and JSON can't write either (RFC 8259 section 6).
///
/// ```
/// use jstrict::Value;
///
/// assert!(Value::try_from(0.5).is_ok());
/// assert!(Value::try_from(f64::NAN).is_err());
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct NonFinite {
    /// Keeps the type closed, so that it can hold more details later.
    _private: (),
}

impl NonFinite {
    /// The error.
    pub(crate) const fn new() -> NonFinite {
        NonFinite { _private: () }
    }
}

impl fmt::Display for NonFinite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON has no number for infinity and NaN")
    }
}

impl fmt::Debug for NonFinite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_debug(f, format_args!("NonFinite"), self)
    }
}

impl error::Error for NonFinite {}

#[cfg(test)]
mod tests {
    use crate::number::{InvalidNumber, NonFinite};
    use alloc::format;

    #[test]
    fn debug_shows_the_message() {
        assert_eq!(
            format!("{:?}", InvalidNumber::new(2)),
            "InvalidNumber(\"the text is not a JSON number from byte 2 on\")"
        );
        assert_eq!(format!("{:?}", NonFinite::new()), "NonFinite(\"JSON has no number for infinity and NaN\")");
    }
}
