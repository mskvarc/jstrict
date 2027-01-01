//! Decimal digits, eight at a time in a word whose lowest byte is the first one.

#![expect(clippy::inline_always, reason = "each of these is a few instructions, and a call would take longer than they do")]

use crate::scan::word::{HIGH, LOW, first};

/// In ASCII, the difference between a digit and its value.
const ZEROS: u64 = LOW * 0x30;

/// For each number of digits up to 16, a block whose last bytes are set for that many digits.
pub(crate) const LAST_BYTES: [[u8; 16]; 17] = last_bytes();

/// Makes that table.
const fn last_bytes() -> [[u8; 16]; 17] {
    let mut table = [[0; 16]; 17];
    let mut left = table.as_mut_slice();
    let mut unused = 16;
    while let Some((block, others)) = left.split_first_mut() {
        let (_, mut last) = block.split_at_mut(unused);
        while let Some((byte, rest)) = last.split_first_mut() {
            *byte = 0xff;
            last = rest;
        }
        left = others;
        unused = unused.saturating_sub(1);
    }
    table
}

/// Returns the values of the first `count` bytes of `word` as digits, with zeros in front. `count` is from 1 to 8.
#[inline(always)]
pub(crate) fn first_digits(word: u64, count: usize) -> u64 {
    (word ^ ZEROS) << (8 * (8 - count) % 64)
}

/// Returns the number of digits that `bytes` starts with.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[inline(always)]
pub(crate) fn digits(bytes: [u8; 8]) -> usize {
    // A byte below `0` borrows in the difference. A byte above `9` reaches its highest bit in the sum, or it's 0xba or
    // more, wraps there, and has that bit in the difference. The digits before the first such byte neither borrow nor
    // carry, so its mark is right. The marks above it can be wrong, and nobody asks for them.
    let word = u64::from_le_bytes(bytes);
    first((word.wrapping_add(LOW * 0x46) | word.wrapping_sub(ZEROS)) & HIGH)
}

/// Returns the highest bit of each byte that isn't the value of a digit.
#[inline(always)]
fn others(values: u64) -> u64 {
    // A digit has a value from 0 to 9 here, and every other byte has 10 or more. The highest bit of each byte is left
    // out of the sums, so they stay below 0x100 and nothing carries from one byte into the next.
    (values | ((values & !HIGH) + LOW * 0x76)) & HIGH
}

/// Returns the integer whose eight digits have the bytes of `values`.
///
/// Neighbours are added up until one number is left: digits to pairs, pairs to fours, and those to eight.
#[inline(always)]
pub(crate) fn eight_digits(values: u64) -> u64 {
    let pairs = (values.wrapping_mul(10) + (values >> 8)) & 0x00ff_00ff_00ff_00ff;
    let fours = (pairs.wrapping_mul(100) + (pairs >> 16)) & 0x0000_ffff_0000_ffff;
    (fours.wrapping_mul(10_000) + (fours >> 32)) & 0xffff_ffff
}

/// Returns the values of the last `count` bytes of `word` as digits, with zeros in front. `count` is from 1 to 8.
#[inline(always)]
pub(crate) fn last_digits(word: u64, count: usize) -> u64 {
    let unused = 8 * (8 - count) % 64;
    (word ^ ZEROS) >> unused << unused
}

/// Whether there's a letter in a `word` that has only bytes of numbers and zero bytes.
#[inline(always)]
pub(crate) fn has_letter(word: u64) -> bool {
    word & (LOW * 0x40) != 0
}

/// Whether a `word` that has only bytes of numbers has nothing but digits. It can be made of several words with `&`.
///
/// Of all the bytes that a number can have, only the digits have this bit.
#[inline(always)]
pub(crate) fn has_only_digits(word: u64) -> bool {
    !word & (LOW * 0x10) == 0
}

/// The first eight bytes of a number without its sign.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Head {
    /// The values of the digits. A byte that isn't a digit has 10 or more.
    values: u64,
    /// The highest bit of the first byte that isn't a digit, or 0.
    point: u64,
}

impl Head {
    /// Looks for the first byte in `word` that isn't a digit.
    #[inline(always)]
    pub(crate) fn new(word: u64) -> Head {
        let values = word ^ ZEROS;
        let others = others(values);
        Head {
            values,
            point: others & others.wrapping_neg(),
        }
    }

    /// Returns the number of digits before that byte.
    #[inline(always)]
    pub(crate) fn whole(self) -> usize {
        first(self.point)
    }

    /// Whether the first byte is the digit 0. Only a number below one starts like that.
    #[inline(always)]
    pub(crate) fn starts_with_zero(self) -> bool {
        let [first, ..] = self.values.to_le_bytes();
        first == 0
    }

    /// Returns the values of the digits up to the point and of `more` digits after it, with zeros in front.
    ///
    /// The point has to be in the word, and so do these digits.
    #[inline(always)]
    pub(crate) fn digits(self, more: usize) -> u64 {
        // The digits before the point move over it, so all of them stand next to each other, with a zero in front.
        let before = (self.point >> 7).wrapping_sub(1);
        let up_to_the_point = (self.point << 1).wrapping_sub(1);
        let joined = (self.values & before) << 8 | self.values & !up_to_the_point;
        // Then the last one moves to the end of the word.
        let unused = 7 - self.whole() - more;
        joined << (8 * unused)
    }
}

/// Returns `text` as a word with zero bytes behind it. The text has fewer than eight bytes.
///
/// It's read as two parts that overlap, so there's no loop whose end the CPU would have to guess.
#[inline(always)]
pub(crate) fn short_word(text: &[u8]) -> u64 {
    let length = text.len();
    if let (Some(first), Some(last)) = (text.first_chunk(), text.last_chunk()) {
        return u64::from(u32::from_le_bytes(*first)) | u64::from(u32::from_le_bytes(*last)) << (8 * (length - 4));
    }
    let byte = |at: usize| u64::from(text.get(at).copied().unwrap_or(0)) << (8 * at);
    byte(0) | byte(1) | byte(2)
}

#[cfg(test)]
mod tests {
    use crate::scan::digits::{Head, eight_digits, first_digits, has_letter, has_only_digits, last_digits, short_word};

    /// Eight digits that are all different.
    const DIGITS: [u8; 8] = *b"91728365";

    /// The integer that `digits` stand for.
    fn integer(digits: &[u8]) -> u64 {
        digits.iter().fold(0, |integer, digit| integer * 10 + u64::from(digit - b'0'))
    }

    #[test]
    fn some_digits_at_either_end_are_an_integer() {
        for count in 1..=8 {
            for other in 0..=u8::MAX {
                let (mut first, mut last) = (DIGITS, DIGITS);
                first[count..].fill(other);
                last[..8 - count].fill(other);
                let read = (first_digits(u64::from_le_bytes(first), count), last_digits(u64::from_le_bytes(last), count));
                let expected = (integer(&DIGITS[..count]), integer(&DIGITS[8 - count..]));
                assert_eq!((eight_digits(read.0), eight_digits(read.1)), expected, "{count}");
            }
        }
    }

    #[test]
    fn a_byte_that_is_no_digit_is_found_wherever_it_is() {
        for at in 0..8 {
            for byte in 0..=u8::MAX {
                let mut bytes = DIGITS;
                bytes[at] = byte;
                let word = u64::from_le_bytes(bytes);
                assert_eq!(Head::new(word).whole(), if byte.is_ascii_digit() { 8 } else { at }, "{byte} at {at}");
                if b"0123456789.+-eE".contains(&byte) {
                    assert_eq!(has_only_digits(word), byte.is_ascii_digit(), "{byte} at {at}");
                    assert_eq!(has_letter(word), byte.is_ascii_alphabetic(), "{byte} at {at}");
                }
            }
        }
    }

    #[test]
    fn a_head_has_the_integer_of_the_digits_around_its_point() {
        for whole in 0..8 {
            for more in 0..8 - whole {
                let mut bytes = DIGITS;
                bytes[whole] = b'.';
                let expected = integer(&[&bytes[..whole], &bytes[whole + 1..=whole + more]].concat());
                assert_eq!(eight_digits(Head::new(u64::from_le_bytes(bytes)).digits(more)), expected, "{whole} and {more}");
            }
        }
    }

    #[test]
    fn a_short_text_is_a_word_with_zero_bytes_behind_it() {
        for length in 0..8 {
            let mut bytes = DIGITS;
            bytes[length..].fill(0);
            assert_eq!(short_word(&DIGITS[..length]).to_le_bytes(), bytes, "{length}");
        }
    }
}
