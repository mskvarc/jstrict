//! Decimal digits, eight at a time in a word whose lowest byte is the first one.

#![expect(clippy::inline_always, reason = "each of these is a few instructions, and a call would take longer than they do")]

use crate::scan::word::{HIGH, LOW, first};

/// In ASCII, the difference between a digit and its value.
const ZEROS: u64 = LOW * 0x30;

/// The bit that every letter of ASCII has, and neither a digit nor a point or a sign.
const LETTER: u64 = LOW * 0x40;

/// Returns the number of digits that `bytes` starts with.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[inline(always)]
pub(crate) fn digits(bytes: [u8; 8]) -> usize {
    first(others(u64::from_le_bytes(bytes) ^ ZEROS))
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
fn eight(values: u64) -> u64 {
    let pairs = (values.wrapping_mul(10) + (values >> 8)) & 0x00ff_00ff_00ff_00ff;
    let fours = (pairs.wrapping_mul(100) + (pairs >> 16)) & 0x0000_ffff_0000_ffff;
    (fours.wrapping_mul(10_000) + (fours >> 32)) & 0xffff_ffff
}

/// For each number of bytes up to eight, a word in which that many of the last bytes have all their bits.
const LAST_BYTES: [u64; 9] = {
    let mut masks = [0; 9];
    let mut mask = 0;
    let mut rest: &mut [u64] = &mut masks;
    while let Some((slot, behind)) = rest.split_first_mut() {
        *slot = mask;
        mask = mask >> 8 | 0xff << 56;
        rest = behind;
    }
    masks
};

/// The last eight bytes of a number or the eight before them.
#[derive(Clone, Copy)]
pub(crate) struct Tail(pub(crate) u64);

impl Tail {
    /// Returns the integer that the last `count` bytes stand for, which have to be digits. `count` is at most 8.
    #[inline(always)]
    pub(crate) fn integer(self, count: usize) -> u64 {
        eight(self.last_values(count))
    }

    /// Whether the last `count` bytes are digits. `count` is at most 8.
    #[inline(always)]
    pub(crate) fn has_only_digits(self, count: usize) -> bool {
        others(self.last_values(count)) == 0
    }

    /// Whether the last byte is the digit 0.
    #[inline(always)]
    pub(crate) fn ends_with_zero(self) -> bool {
        self.0 >> 56 == u64::from(b'0')
    }

    /// Returns the values of the last `count` bytes as digits, with zeros in front.
    #[inline(always)]
    fn last_values(self, count: usize) -> u64 {
        (self.0 ^ ZEROS) & LAST_BYTES.get(count).copied().unwrap_or(u64::MAX)
    }

    /// Whether the first `count` bytes are digits.
    #[inline(always)]
    pub(crate) fn starts_with_digits(self, count: usize) -> bool {
        first(others(self.0 ^ ZEROS)) >= count
    }

    /// Whether there's a letter in the word.
    #[inline(always)]
    pub(crate) fn has_letter(self) -> bool {
        self.0 & LETTER != 0
    }

    /// Returns the position of the first letter, or 8 if there is none.
    #[inline(always)]
    pub(crate) fn first_letter(self) -> usize {
        first(self.0 & LETTER)
    }
}

/// The first eight bytes of a number without its sign.
#[derive(Clone, Copy)]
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

    /// Returns the integer that the digits up to the point and `more` digits after it stand for, without the point.
    ///
    /// The point has to be in the word, and so do these digits.
    #[inline(always)]
    pub(crate) fn integer(self, more: usize) -> u64 {
        // The digits before the point move over it, so all of them stand next to each other, with a zero in front.
        let before = (self.point >> 7).wrapping_sub(1);
        let up_to_the_point = (self.point << 1).wrapping_sub(1);
        let joined = (self.values & before) << 8 | self.values & !up_to_the_point;
        // Then the last one moves to the end of the word.
        let unused = 7 - self.whole() - more;
        eight(joined << (8 * unused))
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
    use crate::scan::digits::{Head, Tail, short_word};

    /// Eight digits that are all different.
    const DIGITS: [u8; 8] = *b"91728365";

    /// The integer that `digits` stand for.
    fn integer(digits: &[u8]) -> u64 {
        digits.iter().fold(0, |integer, digit| integer * 10 + u64::from(digit - b'0'))
    }

    #[test]
    fn a_tail_has_the_integer_of_its_last_digits() {
        for count in 0..=8 {
            let expected = integer(&DIGITS[8 - count..]);
            for before in 0..=u8::MAX {
                let mut bytes = DIGITS;
                bytes[..8 - count].fill(before);
                let tail = Tail(u64::from_le_bytes(bytes));
                assert_eq!(tail.integer(count), expected, "{count}");
                assert!(tail.has_only_digits(count), "{count}");
            }
        }
    }

    #[test]
    fn any_other_byte_among_the_digits_is_found() {
        for at in 0..8 {
            for byte in 0..=u8::MAX {
                let mut bytes = DIGITS;
                bytes[at] = byte;
                let tail = Tail(u64::from_le_bytes(bytes));
                assert_eq!(tail.has_only_digits(8), byte.is_ascii_digit(), "{byte} at {at}");
                assert_eq!(tail.ends_with_zero(), at == 7 && byte == b'0', "{byte} at {at}");
                let is_letter = byte & 0x40 != 0;
                assert_eq!(
                    (tail.has_letter(), tail.first_letter()),
                    (is_letter, if is_letter { at } else { 8 }),
                    "{byte} at {at}"
                );
                let whole = if byte.is_ascii_digit() { 8 } else { at };
                assert_eq!(Head::new(u64::from_le_bytes(bytes)).whole(), whole, "{byte} at {at}");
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
                assert_eq!(Head::new(u64::from_le_bytes(bytes)).integer(more), expected, "{whole} and {more}");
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
