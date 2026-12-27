//! Comparing two texts by the values they stand for.

use crate::{document::Document, raw_value::RawValue};
use alloc::alloc::handle_alloc_error;
use core::alloc::Layout;

impl RawValue {
    /// Whether both texts stand for the same value.
    ///
    /// That's `==` of the two values, which [`Value`](crate::Value) explains: the order of members, the spelling of
    /// numbers and strings, and whitespace make no difference. Two equal texts need one comparison. Otherwise both are
    /// parsed, so if you compare one of them many times, keep it as a [`Document`].
    ///
    /// ```
    /// use jstrict::RawValue;
    ///
    /// let stored = RawValue::parse(r#"{"unit": "C", "value": 21.50}"#)?;
    /// let sent = RawValue::parse(r#"{"value":21.5,"unit":"\u0043"}"#)?;
    /// assert!(stored.is_equivalent(sent));
    /// assert_ne!(stored.as_str(), sent.as_str());
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if one of the texts is longer than 4 GiB, which is more than the parser takes. Only the text that was
    /// written for a [`Value`](crate::Value) can be that long.
    #[must_use]
    pub fn is_equivalent(&self, other: &RawValue) -> bool {
        if self.as_str() == other.as_str() {
            return true;
        }
        let longest = self.as_str().len().max(other.as_str().len());
        assert!(u32::try_from(longest).is_ok(), "a text of {longest} bytes is longer than 4 GiB");
        document(self) == document(other)
    }
}

/// Parses a text that is JSON and not too long, so only memory can be missing. That ends the program here, as it does
/// when a `Vec` grows.
fn document(raw: &RawValue) -> Document {
    Document::parse(raw).unwrap_or_else(|_| handle_alloc_error(Layout::for_value(raw)))
}
