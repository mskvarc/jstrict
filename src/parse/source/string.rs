//! The way from a place in a string to its end.
//!
//! A token starts where the last one ended, so the CPU has to wait for every length that's computed. How the first bytes
//! of a string are read decides how long that takes. The rest of a long one is read in blocks, 64 bytes at a time.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    parse::source::Place,
    scan::{self, level::Level},
};

/// How many words of a string are read before the blocks, where the first bytes are read in words.
const WORDS: usize = 3;

impl<'a> Place<'a> {
    /// Returns the place of the first byte from here on that can't be in a string as it is.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn string_end<L: Level>(self, level: L) -> Place<'a> {
        if L::VALUES_IN_BLOCKS {
            match level.stop_in_16(self.read()) {
                // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
                Some(stop) => unsafe { self.add(stop) },
                // SAFETY: `StringScan` promises that none of the 16 bytes is zero, so all of them are in the text.
                None => unsafe { self.add(16) }.long_string_end(level),
            }
        } else {
            let mut place = self;
            for _ in 0..WORDS {
                match scan::stop(*place.read()) {
                    // SAFETY: `scan::stop` promises that none of the eight bytes is zero, so all of them are in the
                    // text.
                    None => place = unsafe { place.add(8) },
                    // SAFETY: `scan::stop` promises that no byte before the stop is zero, so all of them are in the
                    // text.
                    Some(stop) => return unsafe { place.add(stop) },
                }
            }
            place.long_string_end(level)
        }
    }

    /// Like [`Place::string_end`], for a key, whose length is easy to predict.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn key_end<L: Level>(self, level: L) -> Place<'a> {
        match level.stop_in_16(self.read()) {
            // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
            Some(stop) => unsafe { self.jump(stop) },
            // SAFETY: `StringScan` promises that none of the 16 bytes is zero, so all of them are in the text.
            None => unsafe { self.add(16) }.long_string_end(level),
        }
    }

    /// Like [`Place::string_end`], starting after the first few bytes. Most strings end in the next 64, and where in them
    /// is hard to predict, so the first step finds the end without a jump on it. The others only look for a stop.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    fn long_string_end<L: Level>(self, level: L) -> Place<'a> {
        if let Some(stop) = level.stop_in_64(self.read()) {
            // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
            return unsafe { self.add(stop) };
        }
        // SAFETY: `StringScan` has just promised that none of the 64 bytes is zero, so all of them are in the text.
        let mut place = unsafe { self.add(64) };
        loop {
            if !level.is_plain(place.read())
                && let Some(stop) = level.stop_in_64(place.read())
            {
                // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
                return unsafe { place.add(stop) };
            }
            // SAFETY: one of the two has just promised that none of the 64 bytes is zero, so all of them are in the text.
            place = unsafe { place.add(64) };
        }
    }

    /// Like [`Place::add`], but by a jump on `length`. The CPU predicts the jump and reads the next token before the
    /// scan has finished. A compiler may turn the `match` into an addition, which leads to the same place but takes
    /// longer.
    ///
    /// # Safety
    ///
    /// The text has at least `length` bytes from here on.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    unsafe fn jump(self, length: usize) -> Place<'a> {
        macro_rules! arms {
            ($($known:literal)*) => {
                match length {
                    // SAFETY: the caller has made sure that the text continues for `length` bytes, and this arm adds
                    // exactly that many.
                    $($known => unsafe { self.add($known) },)*
                    // SAFETY: the caller has made sure that the text continues for `length` bytes.
                    other => unsafe { self.add(other) },
                }
            };
        }
        arms!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15)
    }
}
