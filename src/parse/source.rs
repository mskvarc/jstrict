//! The text that the parser reads, by places in it.
//!
//! All pointers of the parser are here. The only other place in the parser with unsafe code is `read`, which takes over
//! the buffer of a text. A [`Place`] is a pointer that's never past the end of the text, and [`PADDING`] zero bytes
//! follow the text. So every read of a fixed number of bytes stays in the buffer without a check.
//!
//! This rests on three things. [`PaddedText`] keeps the zero bytes after the text, and nothing else can create one. A
//! place only moves forward over bytes that aren't zero, so it can't leave the text. The scans say which bytes those
//! are, and `scan` documents what they promise. Each `SAFETY` comment names the one it needs.
//!
//! No token contains a zero byte. So a zero byte in the text ends a scan in the same way as the end of the text, and
//! only a fault has to tell the two apart.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    parse::{
        expected::Expected,
        fault::{Fault, FaultKind, FirstFault, Stopped},
        padded::{PADDING, PaddedText},
    },
    scan::{self, level::Level},
};
use core::{marker::PhantomData, ptr::NonNull};

mod escape;
mod number;
mod text;

/// How many words of a string are read before the blocks, where the first bytes are read in words.
const WORDS: usize = 3;

/// A text while somebody reads it.
pub(super) struct Reading<'t> {
    /// The text and the zero bytes.
    padded: PaddedText<'t>,
    /// The fault that the reader has stopped at.
    fault: FirstFault,
}

/// The text.
///
/// Every function that reads a token gets a copy of this. It has two words, so that it goes there in registers.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    /// The place of its first byte.
    start: Place<'a>,
    /// The text and what is known about it.
    reading: &'a Reading<'a>,
}

/// The place of a byte in a [`PaddedText`], or the end of the text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place<'a> {
    /// The byte, or the first zero byte after the text.
    byte: NonNull<u8>,
    /// Borrows the text, so that nothing changes or moves it while there's a place in it.
    text: PhantomData<&'a [u8]>,
}

/// A byte of the text and its place, or the end of the text. The parser moves from one to the next.
#[derive(Clone, Copy)]
pub(super) struct Byte<'a> {
    /// Where it is.
    place: Place<'a>,
    /// The byte itself, or 0 at the end of the text.
    value: u8,
}

impl<'t> Reading<'t> {
    /// Starts reading `padded`.
    pub(super) fn new(padded: PaddedText<'t>) -> Reading<'t> {
        Reading {
            padded,
            fault: FirstFault::default(),
        }
    }

    /// Returns the fault that a reader has stopped at.
    pub(super) fn fault(&self, stopped: Stopped) -> Fault {
        self.fault.found(stopped)
    }
}

impl<'a> Source<'a> {
    /// Returns the text that `reading` is about.
    #[inline(always)]
    pub(super) fn new(reading: &'a Reading<'a>) -> Source<'a> {
        Source {
            start: Place {
                byte: NonNull::from(reading.padded.bytes()).cast(),
                text: PhantomData,
            },
            reading,
        }
    }

    /// Returns the length of the text in bytes, without the zero bytes.
    pub(super) fn len(self) -> usize {
        self.reading.padded.len()
    }

    /// Returns the byte at `offset`, or `None` from the end of the text on.
    pub(super) fn get(self, offset: usize) -> Option<u8> {
        if offset < self.len() {
            self.reading.padded.bytes().get(offset).copied()
        } else {
            None
        }
    }

    /// Returns the bytes from `start` up to `end`.
    pub(super) fn between(self, start: Place<'a>, end: Place<'a>) -> &'a [u8] {
        let range = self.offset(start)..self.offset(end);
        self.reading.padded.bytes().get(range).unwrap_or_default()
    }

    /// Returns the text from `start` up to `end`, without looking at either.
    ///
    /// # Safety
    ///
    /// The bytes of the source are UTF-8. Both are places in it, `end` isn't before `start`, and no character crosses one of
    /// them.
    #[expect(unsafe_code, reason = "every key and every number goes through here, and the check would be a part of its time")]
    #[inline(always)]
    pub(super) unsafe fn text_between(self, start: Place<'a>, end: Place<'a>) -> &'a str {
        let length = self.offset(end).wrapping_sub(self.offset(start));
        // SAFETY: the caller has made sure that both places are in the text, one after the other, so all these bytes are
        // in the buffer. It's borrowed for `'a`, so nobody writes to them.
        let bytes = unsafe { NonNull::slice_from_raw_parts(start.byte, length).as_ref() };
        // SAFETY: the caller has made sure that these bytes are UTF-8 and that no character crosses their borders.
        unsafe { str::from_utf8_unchecked(bytes) }
    }

    /// Returns the place of the first byte.
    pub(super) fn start(self) -> Place<'a> {
        self.start
    }

    /// Returns the offset of `place`, which has to be a place in this source.
    #[inline]
    pub(super) fn offset(self, place: Place<'a>) -> usize {
        place.byte.addr().get().wrapping_sub(self.start.byte.addr().get())
    }

    /// Returns the place at `offset`, or the end of the text if `offset` is past it.
    #[expect(unsafe_code, reason = "a place is a pointer")]
    #[inline]
    pub(super) fn place(self, offset: usize) -> Place<'a> {
        let offset = offset.min(self.len());
        // SAFETY: the minimum with the length keeps the place in the text.
        unsafe { self.start.add(offset) }
    }

    /// Whether `place` is after the last byte.
    pub(super) fn is_end(self, place: Place<'a>) -> bool {
        self.offset(place) == self.len()
    }

    /// Stops at `fault`.
    #[inline(always)]
    pub(super) fn stop(self, fault: Fault) -> Stopped {
        self.reading.fault.stop(fault)
    }

    /// Returns the fault that a reader of this text has stopped at.
    pub(super) fn fault(self, stopped: Stopped) -> Fault {
        self.reading.fault(stopped)
    }

    /// Stops because there's no memory for what is at `offset`.
    #[cold]
    #[inline(never)]
    pub(super) fn no_memory(self, offset: usize) -> Stopped {
        self.stop(Fault::no_memory(offset))
    }

    /// Stops at the character at `place`, or at the end of the text there, where `expected` has to be.
    #[cold]
    #[inline(never)]
    pub(super) fn stop_at(self, expected: Expected, place: Place<'a>) -> Stopped {
        self.stop(self.unexpected(expected, place))
    }

    /// Returns the fault of the character at `place`, or of the end of the text there, where `expected` has to be.
    #[cold]
    #[inline(never)]
    pub(super) fn unexpected(self, expected: Expected, place: Place<'a>) -> Fault {
        self.unexpected_at(expected, self.offset(place))
    }

    /// Like [`Source::unexpected`], for the place at `offset`.
    pub(super) fn unexpected_at(self, expected: Expected, offset: usize) -> Fault {
        let kind = if offset < self.len() {
            FaultKind::Character(expected)
        } else {
            FaultKind::End(expected)
        };
        Fault::new(kind, offset)
    }
}

impl<'a> Byte<'a> {
    /// Reads the byte at `place`.
    #[inline]
    fn at(place: Place<'a>) -> Byte<'a> {
        let [value] = *place.read();
        Byte { place, value }
    }

    /// Returns where it is.
    #[inline]
    pub(super) fn place(self) -> Place<'a> {
        self.place
    }

    /// Returns the byte itself, or 0 at the end of the text.
    #[inline]
    pub(super) fn value(self) -> u8 {
        self.value
    }

    /// Returns the place after it. A zero byte isn't passed, so at the end of the text this is the end again.
    #[expect(unsafe_code, reason = "a step over a byte that is known needs no check")]
    #[inline]
    pub(super) fn behind(self) -> Place<'a> {
        let length = usize::from(self.value != 0);
        // SAFETY: `PaddedText` has zero bytes after the text, so a byte that isn't zero is in the text. `Byte::at` is
        // the only way to make a byte, and nothing writes to the text, so the value is still what's there.
        unsafe { self.place.add(length) }
    }
}

impl<'a> Place<'a> {
    /// Returns the place `length` bytes further on.
    ///
    /// # Safety
    ///
    /// The text has at least `length` bytes from here on.
    #[expect(unsafe_code, reason = "a place is one register, and a step needs no check of the length")]
    #[inline]
    unsafe fn add(self, length: usize) -> Place<'a> {
        Place {
            // SAFETY: the caller has made sure that the text continues for `length` bytes, so the pointer stays in the
            // buffer.
            byte: unsafe { self.byte.add(length) },
            text: PhantomData,
        }
    }

    /// Returns the `N` bytes from here on.
    #[expect(unsafe_code, reason = "a read needs no check of the length")]
    #[inline]
    fn read<const N: usize>(self) -> &'a [u8; N] {
        const { assert!(N <= PADDING, "a read is no longer than the zero bytes") };
        // SAFETY: no place is past the end of the text, and `PaddedText` has at least `N` more bytes there. It's
        // borrowed for `'a`, so nobody writes to them.
        unsafe { self.byte.cast().as_ref() }
    }

    /// Returns the byte here.
    #[inline(always)]
    pub(super) fn byte(self) -> Byte<'a> {
        Byte::at(self)
    }

    /// Returns the eight bytes from here on as a word, the first one lowest. After the end of the text they are zero.
    #[inline(always)]
    pub(super) fn word(self) -> u64 {
        u64::from_le_bytes(*self.read())
    }

    /// Whether the text continues with `name` here.
    #[inline]
    pub(super) fn starts_with<const N: usize>(self, name: &[u8; N]) -> bool {
        self.read() == name
    }

    /// Returns the place after `name`, or `None` if the text doesn't continue with it here or if there's a zero byte in
    /// it.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    pub(super) fn behind_name<const N: usize>(self, name: &[u8; N]) -> Option<Place<'a>> {
        let is_here = self.starts_with(name) && !name.contains(&0);
        // SAFETY: the text has the bytes of the name here, and none of them is zero, so all of them are in the text.
        is_here.then(|| unsafe { self.add(N) })
    }

    /// Returns the quotation mark after a comma that is here, or `None` if there's anything else.
    #[inline(always)]
    pub(super) fn quote_behind_comma(self) -> Option<Byte<'a>> {
        self.starts_with(b",\"").then(|| Byte {
            place: Byte { place: self, value: b',' }.behind(),
            value: b'"',
        })
    }

    /// Returns the byte after a comma that is here, unless that is whitespace. Returns `None` if there's anything else.
    #[inline(always)]
    pub(super) fn token_behind_comma(self) -> Option<Byte<'a>> {
        let next = Byte::at(self.behind_name(b",")?);
        (next.value > b' ').then_some(next)
    }

    /// Returns the byte after a colon that is here, or after the colon and a space. Returns `None` if there's anything else
    /// or more whitespace.
    #[inline(always)]
    pub(super) fn token_behind_colon(self) -> Option<Byte<'a>> {
        let next = Byte::at(self.behind_name(b":")?);
        if next.value > b' ' {
            return Some(next);
        }
        let next = Byte::at(self.behind_name(b": ")?);
        (next.value > b' ').then_some(next)
    }

    /// Returns the first byte of the next token from here on, after any whitespace (RFC 8259 section 2).
    #[inline(always)]
    pub(super) fn token<L: Level>(self, _: L) -> Byte<'a> {
        let byte = Byte::at(self);
        if byte.value > b' ' { byte } else { self.token_behind_whitespace() }
    }

    /// Like [`Place::token`], for when there may be something to skip.
    #[cold]
    #[inline(never)]
    fn token_behind_whitespace(self) -> Byte<'a> {
        let mut byte = Byte::at(self);
        loop {
            // The compiler unrolls these steps, so the CPU learns for each one how often it's the last.
            for _ in 0..8 {
                if !matches!(byte.value, b' ' | b'\t' | b'\n' | b'\r') {
                    return byte;
                }
                byte = Byte::at(byte.behind());
            }
            byte = Byte::at(byte.place.behind_indentation());
        }
    }

    /// Skips eight spaces at a time, and returns the first place where fewer than eight follow.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline]
    fn behind_indentation(self) -> Place<'a> {
        let mut place = self;
        while place.starts_with(b"        ") {
            // SAFETY: a space isn't a zero byte, and `PaddedText` has zero bytes right after the text, so all eight are
            // in the text.
            place = unsafe { place.add(8) };
        }
        place
    }

    /// Returns the first byte from here on that can't be in a string as it is.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    pub(super) fn string_end<L: Level>(self, level: L) -> Byte<'a> {
        if L::VALUES_IN_BLOCKS {
            match level.stop_in_16(self.read()) {
                // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
                Some(stop) => Byte::at(unsafe { self.add(stop) }),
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
                    Some(stop) => return Byte::at(unsafe { place.add(stop) }),
                }
            }
            place.long_string_end(level)
        }
    }

    /// Like [`Place::string_end`], for a key, whose length is easy to predict.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    pub(super) fn key_end<L: Level>(self, level: L) -> Byte<'a> {
        match level.stop_in_16(self.read()) {
            // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
            Some(stop) => Byte::at(unsafe { self.jump(stop) }),
            // SAFETY: `StringScan` promises that none of the 16 bytes is zero, so all of them are in the text.
            None => unsafe { self.add(16) }.long_string_end(level),
        }
    }

    /// Like [`Place::string_end`], starting after the first few bytes. Most strings end soon after them, so the first
    /// step is shorter than the others.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    fn long_string_end<L: Level>(self, level: L) -> Byte<'a> {
        if let Some(stop) = level.stop_in_32(self.read()) {
            // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
            return Byte::at(unsafe { self.add(stop) });
        }
        // SAFETY: `StringScan` has just promised that none of the 32 bytes is zero, so all of them are in the text.
        let mut place = unsafe { self.add(32) };
        loop {
            match level.stop_in_64(place.read()) {
                // SAFETY: `StringScan` promises that none of the 64 bytes is zero, so all of them are in the text.
                None => place = unsafe { place.add(64) },
                // SAFETY: `StringScan` promises that no byte before the stop is zero, so all of them are in the text.
                Some(stop) => return Byte::at(unsafe { place.add(stop) }),
            }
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
    #[inline]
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

#[cfg(test)]
mod tests;
