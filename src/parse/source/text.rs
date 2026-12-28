//! Texts between two places, for a build that copies them.
//!
//! A run of the parser has one text, so both places are in that one. Their type only says that both texts are borrowed for as
//! long.

use crate::{
    inline_text::{SIZE, Text, TextWithFront},
    parse::{
        padded::PADDING,
        source::{Byte, Place},
    },
};

const _: () = assert!(SIZE <= PADDING, "a block of a short text goes past the zero bytes");

impl<'a> Byte<'a> {
    /// Returns the text between this quotation mark and the one at `end`, which is in the same text. If either is another
    /// byte, it's empty.
    #[expect(unsafe_code, reason = "a check of what is known would take as long as the copy of the text")]
    #[inline]
    pub(in crate::parse) fn quoted(self, end: Byte<'a>) -> Text<'a> {
        let start = self.behind();
        let are_quotes = self.value == b'"' && end.value == b'"';
        let length = if are_quotes { start.distance(end.place) } else { 0 };
        // SAFETY: both quotation marks are bytes of one text, so what is between them is too. They are ASCII, so it starts
        // and ends between two characters. `PaddedText` has enough bytes behind every place, and is borrowed for `'a`.
        Text::WithFront(unsafe { TextWithFront::new(start.byte, length) })
    }

    /// Returns the text from this byte to `end`, which is in the same text. If either isn't next to an ASCII character, it's
    /// empty.
    #[expect(unsafe_code, reason = "a check of what is known would take as long as the copy of the text")]
    #[inline]
    pub(in crate::parse) fn text_to(self, end: Place<'a>) -> Text<'a> {
        let [behind] = *end.read();
        // Only the bytes from 0x80 to 0xBF are inside a character (RFC 3629 section 3).
        let is_whole = self.value.is_ascii() && !(0x80..0xC0).contains(&behind);
        let length = if is_whole { self.place.distance(end) } else { 0 };
        // SAFETY: both places are in one text or at its end. They are between two characters, because no character has the
        // byte at them inside. `PaddedText` has enough bytes behind every place, and is borrowed for `'a`.
        Text::WithFront(unsafe { TextWithFront::new(self.place.byte, length) })
    }
}

impl<'a> Place<'a> {
    /// Returns the number of bytes from here to `end`, or zero if that's before this place.
    #[inline]
    fn distance(self, end: Place<'a>) -> usize {
        end.byte.addr().get().saturating_sub(self.byte.addr().get())
    }
}
