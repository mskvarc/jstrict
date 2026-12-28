//! The parts of a string with an escape, read from a place.
//!
//! These functions are for escapes that are right. Where they find anything else they return `None`, and
//! `parse::escape` works out what is wrong.

use crate::{
    parse::source::{Byte, Place},
    scan::level::Level,
};

/// Not a digit. It has bits that no digit has.
const NO_DIGIT: u8 = 0xf0;

/// The value of [`digit`] for each byte.
const DIGITS: [u8; 256] = {
    let mut digits = [NO_DIGIT; 256];
    let (mut rest, mut byte): (&mut [u8], u8) = (&mut digits, 0);
    while let Some((entry, behind)) = rest.split_first_mut() {
        *entry = digit(byte);
        (rest, byte) = (behind, byte.wrapping_add(1));
    }
    digits
};

/// The value of [`short`] for each byte.
const SHORT: [u8; 256] = {
    let mut characters = [0; 256];
    let (mut rest, mut byte): (&mut [u8], u8) = (&mut characters, 0);
    while let Some((entry, behind)) = rest.split_first_mut() {
        *entry = short(byte);
        (rest, byte) = (behind, byte.wrapping_add(1));
    }
    characters
};

/// Returns the digit that `byte` stands for in base 16, or [`NO_DIGIT`].
const fn digit(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => NO_DIGIT,
    }
}

/// Returns the character that `byte` stands for after a backslash, or 0 if it stands for none or isn't enough (RFC 8259
/// section 7).
const fn short(byte: u8) -> u8 {
    match byte {
        b'"' | b'\\' | b'/' => byte,
        b'b' => 0x08,
        b'f' => 0x0c,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        _ => 0,
    }
}

/// Some bytes of a string, and how many of them are in the string as they are.
pub(in crate::parse) struct Plain<'a> {
    /// The bytes. After the plain ones, they mean nothing.
    pub(in crate::parse) block: &'a [u8; 16],
    /// The number of plain bytes at the start of the block.
    pub(in crate::parse) length: usize,
    /// The first byte after the plain ones. If all of them are plain, it can be plain too.
    pub(in crate::parse) behind: Byte<'a>,
}

#[expect(clippy::inline_always, reason = "they are part of a function that is compiled for a level")]
impl<'a> Place<'a> {
    /// Returns the next 16 bytes of a string, and how many of them come before an escape, the end of the string or a
    /// fault.
    #[expect(unsafe_code, reason = "a step over what the scan has passed needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn plain<L: Level>(self, level: L) -> Plain<'a> {
        let block = self.read();
        let length = level.stop_in_16(block).unwrap_or(block.len());
        // SAFETY: `StringScan` promises that no byte before the stop is zero, or none of the 16 if there's no stop, so
        // all of them are in the text.
        let behind = unsafe { self.add(length) };
        Plain {
            block,
            length,
            behind: Byte::at(behind),
        }
    }

    /// Reads the escape of one character whose backslash is here. Returns what it stands for and the place after it, or
    /// `None` for a `\u` escape and for a fault.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn short_escape(self) -> Option<(u8, Place<'a>)> {
        let [b'\\', character] = *self.read() else { return None };
        let value = *SHORT.get(usize::from(character))?;
        // SAFETY: the first byte is a backslash. The table has a 0 for a zero byte, so the second one isn't zero either,
        // and both are in the text.
        (value != 0).then(|| (value, unsafe { self.add(2) }))
    }

    /// Reads the `\u` escape whose backslash is here, or the two of a surrogate pair. Returns the character and the
    /// place after it, or `None` for a fault.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    pub(in crate::parse) fn unicode_escape(self) -> Option<(char, Place<'a>)> {
        let [b'\\', b'u', first @ .., b0, b1, b2, b3, b4, b5] = *self.read::<12>() else {
            return None;
        };
        let first = code_unit(first)?;
        if let Some(character) = char::from_u32(first) {
            // SAFETY: a backslash, a `u` and four digits aren't zero bytes, so all six are in the text.
            return Some((character, unsafe { self.add(6) }));
        }
        let [b'\\', b'u', second @ ..] = [b0, b1, b2, b3, b4, b5] else { return None };
        let second = code_unit(second)?;
        // RFC 8259 section 7: the first half is from D800 to DBFF, and the second from DC00 to DFFF.
        if first >= 0xdc00 || second & 0xfc00 != 0xdc00 {
            return None;
        }
        let character = char::from_u32(0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00))?;
        // SAFETY: two times a backslash, a `u` and four digits aren't zero bytes, so all twelve are in the text.
        Some((character, unsafe { self.add(12) }))
    }
}

/// Returns the value of four digits in base 16, or `None` if one of them isn't a digit.
#[inline]
fn code_unit(digits: [u8; 4]) -> Option<u32> {
    let [first, second, third, fourth] = digits.map(|digit| u32::from(DIGITS.get(usize::from(digit)).copied().unwrap_or(NO_DIGIT)));
    let is_right = (first | second | third | fourth) < u32::from(NO_DIGIT);
    is_right.then_some(first << 12 | second << 8 | third << 4 | fourth)
}
