//! From the end of a key or a value over the colon or the comma to what comes next (RFC 8259 section 2).
//!
//! In nearly every text the next byte is where these functions look for it, so one load and one comparison take all of
//! it together. If it isn't, they return `None`, and the caller goes there token by token.

#![expect(clippy::inline_always, reason = "a call for each token would take longer than the step")]

use crate::parse::source::{Byte, Place};

impl<'a> Place<'a> {
    /// Returns the quotation mark of the next string if one ends here, with its closing quotation mark, and only a comma is
    /// between the two. Otherwise it returns `None`.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn quote_behind_string(self) -> Option<Byte<'a>> {
        let word = u32::from_le_bytes(*self.read());
        // The fourth byte can be anything.
        (word << 8 == u32::from_le_bytes(*b"\0\",\"")).then(|| Byte {
            // SAFETY: neither the quotation mark nor the comma is a zero byte, so both are in the text.
            place: unsafe { self.add(2) },
            value: b'"',
        })
    }

    /// Returns the quotation mark after a comma that is here, or `None` if there's anything else.
    #[inline(always)]
    pub(in crate::parse) fn quote_behind_comma(self) -> Option<Byte<'a>> {
        self.starts_with(b",\"").then(|| Byte {
            place: Byte { place: self, value: b',' }.behind(),
            value: b'"',
        })
    }

    /// Returns the byte after a comma that is here, unless that is whitespace. Returns `None` if there's anything else.
    #[cfg(feature = "serde")]
    #[inline(always)]
    pub(in crate::parse) fn token_behind_comma(self) -> Option<Byte<'a>> {
        let next = Byte::at(self.behind_name(b",")?);
        (next.value > b' ').then_some(next)
    }

    /// Returns the byte after a colon that is here, or after the colon and a space. Returns `None` if there's anything else
    /// or more whitespace.
    #[cfg(feature = "serde")]
    #[inline(always)]
    pub(in crate::parse) fn token_behind_colon(self) -> Option<Byte<'a>> {
        let next = Byte::at(self.behind_name(b":")?);
        if next.value > b' ' {
            return Some(next);
        }
        let next = Byte::at(self.behind_name(b": ")?);
        (next.value > b' ').then_some(next)
    }

    /// Returns the first byte of the value of a member whose key ends here, with its closing quotation mark. Returns `None`
    /// if there's anything but a colon and at most one space between the two.
    ///
    /// One load and one comparison take the quotation mark and the colon together, which is all there is in a text without
    /// spaces, and nearly all in an indented one.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn value_behind_key(self) -> Option<Byte<'a>> {
        let word = u32::from_le_bytes(*self.read());
        let [quote, colon, first, second] = word.to_le_bytes();
        if u16::from_le_bytes([quote, colon]) != u16::from_le_bytes(*b"\":") {
            return None;
        }
        if first > b' ' {
            // SAFETY: neither the quotation mark nor the colon is a zero byte, so both are in the text.
            let place = unsafe { self.add(2) };
            return Some(Byte { place, value: first });
        }
        (first == b' ' && second > b' ').then(|| Byte {
            // SAFETY: the quotation mark, the colon and the space aren't zero bytes, so all of them are in the text.
            place: unsafe { self.add(3) },
            value: second,
        })
    }
}
