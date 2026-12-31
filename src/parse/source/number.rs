//! Moves the parser forward inside a number, whose grammar is in `number`.

#![expect(clippy::inline_always, reason = "the parser goes over most numbers in fewer steps than a call takes")]

use crate::{number::grammar::Cursor, parse::source::Byte, scan};

impl Cursor for Byte<'_> {
    #[inline(always)]
    fn byte(self) -> u8 {
        self.value
    }

    #[inline(always)]
    fn step(self) -> Self {
        Byte::at(self.behind())
    }

    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    fn skip_digits(self) -> Self {
        if scan::DIGITS_IN_BLOCKS {
            return self.skip_many_digits();
        }
        let mut place = self.place;
        loop {
            match scan::digits(*place.read()) {
                // SAFETY: `scan::digits` promises that all eight bytes are digits, so they are in the text.
                8 => place = unsafe { place.add(8) },
                // SAFETY: `scan::digits` promises that this many bytes are digits, so they are in the text.
                count => return Byte::at(unsafe { place.add(count) }),
            }
        }
    }

    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    fn skip_many_digits(self) -> Self {
        let mut place = self.place;
        loop {
            match scan::digits_in_block(place.read()) {
                // SAFETY: `digits_in_block` promises that all 16 bytes are digits, so they are in the text.
                16 => place = unsafe { place.add(16) },
                // SAFETY: `digits_in_block` promises that this many bytes are digits, so they are in the text.
                count => return Byte::at(unsafe { place.add(count) }),
            }
        }
    }
}
