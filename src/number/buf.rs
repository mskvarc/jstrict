//! A number that owns its text.

use crate::{
    inline_text::InlineText,
    memory::NoMemory,
    number::{InvalidNumber, Number, grammar},
};
use core::{borrow::Borrow, fmt, ops::Deref, str::FromStr};

/// A JSON number that owns its text, as `String` owns a `str`.
///
/// It dereferences to [`Number`], which has the methods that read it. You get one from a text with `parse`, from any
/// integer with `From`, and from a float with `TryFrom`. A float gets the shortest text that reads back as the same
/// float, written like `Number::toString` of ECMA-262. The one difference is negative zero, which becomes `-0` and
/// keeps its sign.
///
/// The shortest text isn't always the exact value of the float. 2^60 as an `f64` becomes `1152921504606847000`, while
/// as an `i64` it keeps every digit.
///
/// ```
/// use jstrict::NumberBuf;
///
/// let price: NumberBuf = "10.50".parse()?;
/// assert_eq!(price.to_string(), "10.50");
/// assert_eq!(NumberBuf::from(7_u8).to_string(), "7");
/// assert_eq!(NumberBuf::try_from(1e21)?.to_string(), "1e+21");
///
/// let float = NumberBuf::try_from(1_152_921_504_606_846_976.0)?;
/// assert_eq!(float.to_string(), "1152921504606847000");
/// assert_ne!(float, NumberBuf::from(1_152_921_504_606_846_976_i64));
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Clone)]
pub struct NumberBuf {
    /// A number as RFC 8259 section 6 defines it.
    text: InlineText,
}

impl NumberBuf {
    /// The number `text`, which the grammar of RFC 8259 section 6 has to have accepted already.
    pub(crate) fn from_text(text: &str) -> NumberBuf {
        NumberBuf::holding(text.into())
    }

    /// The number whose text is `text`, which the grammar of RFC 8259 section 6 has to have accepted already.
    #[inline]
    pub(crate) fn holding(text: InlineText) -> NumberBuf {
        let written = text.as_str();
        debug_assert_eq!(grammar::measure(written.as_bytes()), Ok(written.len()), "{written:?} is no number");
        NumberBuf { text }
    }

    /// Makes a copy with an allocation of its own, as [`InlineText::leave_block`] does.
    pub(crate) fn leave_block(&mut self) -> Result<(), NoMemory> {
        self.text.leave_block()
    }

    /// Returns the text as it's stored.
    #[inline]
    pub(crate) fn text(&self) -> &InlineText {
        &self.text
    }

    /// Whether both numbers have the same text.
    #[inline]
    pub(crate) fn is_spelled_like(&self, other: &NumberBuf) -> bool {
        self.text == other.text
    }
}

impl Deref for NumberBuf {
    type Target = Number;

    fn deref(&self) -> &Number {
        Number::from_text(self.text.as_str())
    }
}

impl AsRef<Number> for NumberBuf {
    fn as_ref(&self) -> &Number {
        self
    }
}

impl Borrow<Number> for NumberBuf {
    fn borrow(&self) -> &Number {
        self
    }
}

impl FromStr for NumberBuf {
    type Err = InvalidNumber;

    fn from_str(text: &str) -> Result<NumberBuf, InvalidNumber> {
        match grammar::measure(text.as_bytes()) {
            Ok(end) if end == text.len() => Ok(NumberBuf::from_text(text)),
            Ok(offset) | Err(offset) => Err(InvalidNumber::new(offset)),
        }
    }
}

impl fmt::Display for NumberBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl fmt::Debug for NumberBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

#[cfg(test)]
mod tests {
    use crate::number::NumberBuf;

    #[test]
    fn a_whole_text_is_a_number_or_has_a_fault() {
        let parse = |text: &str| text.parse::<NumberBuf>().map(|number| number.as_str() == text).map_err(|error| error.offset());
        assert_eq!(parse("-12.50e+3"), Ok(true));
        assert_eq!(parse("01"), Err(1));
        assert_eq!(parse("1 "), Err(1));
        assert_eq!(parse("1e"), Err(2));
        assert_eq!(parse(""), Err(0));
    }
}
