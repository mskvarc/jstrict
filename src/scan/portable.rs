//! Scans a block as two words, for a target without vectors.

use crate::scan::{
    digits,
    digits::{eight_digits, first_digits},
    level::{Level, Task},
    stop,
    stops::Stops,
    strings::StringScan,
    structure::{Marks, StructureScan},
    word::{HIGH, LOW, marks_from_the_first},
};

/// The number of bits that a byte has in the marks.
pub(crate) const WIDTH: usize = 1;

/// The level that needs no vectors, so every CPU has it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Portable;

impl Level for Portable {
    #[inline(never)]
    fn run<T: Task>(self, task: T) -> T::Answer {
        task.at(self)
    }
}

/// Every answer comes from [`stop`].
impl StringScan for Portable {
    const VALUES_IN_BLOCKS: bool = false;

    #[inline]
    fn stop_in_16(self, block: &[u8; 16]) -> Option<usize> {
        stop_in_block(block)
    }

    #[inline]
    fn stop_in_64(self, block: &[u8; 64]) -> Option<usize> {
        let (blocks, _) = block.as_chunks::<16>();
        let mut starts = blocks.iter().zip([0, 16, 32, 48]);
        starts.find_map(|(block, start)| stop_in_block(block).map(|position| start + position))
    }

    #[inline]
    fn is_plain(self, block: &[u8; 64]) -> bool {
        self.stop_in_64(block).is_none()
    }
}

impl StructureScan for Portable {
    #[inline]
    fn marks_in_64(self, block: &[u8; 64]) -> Marks {
        let mut marks = Marks::NONE;
        for (position, byte) in block.iter().enumerate() {
            match byte {
                b'"' => marks.quotes |= 1 << position,
                b'\\' => marks.backslashes |= 1 << position,
                b'[' | b'{' => marks.opening |= 1 << position,
                b']' | b'}' => marks.closing |= 1 << position,
                _ => {}
            }
        }
        marks
    }
}

/// Returns the integers whose eight digits have the bytes of `first` and of `second`.
#[inline]
pub(crate) fn two_integers(first: u64, second: u64) -> (u64, u64) {
    (eight_digits(first), eight_digits(second))
}

/// Returns the integer whose digits are the last ones of `block`, as many as `used` has bytes that are set. It's a block of
/// [`LAST_BYTES`](crate::scan::digits::LAST_BYTES).
#[inline]
pub(crate) fn last_integer(block: &[u8; 16], used: &[u8; 16]) -> u64 {
    let halves = |block: &[u8; 16]| {
        let both = u128::from_le_bytes(*block);
        ((both & 0xffff_ffff_ffff_ffff) as u64, (both >> 64) as u64)
    };
    let ((first, last), (first_used, last_used)) = (halves(block), halves(used));
    eight_digits(first_digits(first, 8) & first_used) * 100_000_000 + eight_digits(first_digits(last, 8) & last_used)
}

/// Returns how many digits `block` starts with.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[inline]
pub(crate) fn digits_in_block(block: &[u8; 16]) -> usize {
    match block.as_chunks() {
        ([first, second], []) => match digits(*first) {
            8 => 8 + digits(*second),
            count => count,
        },
        _ => 0,
    }
}

/// Returns the position in `block` of the first byte that can't be in a string as it is, which [`stop`] finds in each
/// half. Returns `None` only if there isn't one.
///
/// The memory safety of the parser depends on this being right, because the parser steps over the bytes before the
/// position, or over all 16, without a check.
#[inline]
pub(crate) fn stop_in_block(block: &[u8; 16]) -> Option<usize> {
    let [low, high] = words(block);
    stop(low).or_else(|| stop(high).map(|position| 8 + position))
}

/// Returns the positions in `block` of all the bytes of which [`stop_in_block`] finds the first.
#[inline]
pub(crate) fn stops_in_block(block: &[u8; 16]) -> Stops<WIDTH> {
    gathered(words(block).map(marks))
}

/// Returns the same positions for each of four blocks, or `None` if there are none in any of them, which takes only one
/// test.
#[inline]
pub(crate) fn stops_in_blocks(blocks: &[[u8; 16]; 4]) -> Option<[Stops<WIDTH>; 4]> {
    let words = blocks.each_ref().map(words);
    // These marks are only right up to the first one, but they take fewer steps and are enough to tell that there are
    // none.
    let all = words.iter().flatten().fold(0, |all, &word| all | marks_from_the_first(word));
    (all != 0).then(|| words.map(|words| gathered(words.map(marks))))
}

/// Whether one of the bytes of `block` that `mask` keeps can't be in a string as it is. A mask has all bits of a byte or
/// none. The block has 16 to 32 bytes.
#[inline]
pub(crate) fn has_stop_within<const N: usize>(block: &[u8; N], mask: &[u8; N]) -> bool {
    let kept = |block: Option<&[u8; 16]>, mask: Option<&[u8; 16]>| {
        let (Some(block), Some(mask)) = (block, mask) else { return true };
        let (block, mask) = (words(block), words(mask).map(u64::from_le_bytes));
        block.into_iter().zip(mask).any(|(word, mask)| marks(word) & mask != 0)
    };
    kept(block.first_chunk(), mask.first_chunk()) || kept(block.last_chunk(), mask.last_chunk())
}

/// Splits a block into its two halves.
#[inline]
fn words(block: &[u8; 16]) -> [[u8; 8]; 2] {
    let [b0, b1, b2, b3, b4, b5, b6, b7, high @ ..] = *block;
    [[b0, b1, b2, b3, b4, b5, b6, b7], high]
}

/// Gathers the marks of two words into one bit for each byte. In `marks`, only the highest bit of a byte can be set.
///
/// The shift moves the mark of byte `n` to bit `8 * n`, and the factor takes it from there to bit `56 + n`. No other
/// product of two bits ends at the same position as this or another one, so no sum carries into these eight bits.
#[inline]
fn gathered(marks: [u64; 2]) -> Stops<WIDTH> {
    let [low, high] = marks.map(|marks| (marks >> 7).wrapping_mul(0x0102_0408_1020_4080) >> 56);
    Stops::new(low | high << 8)
}

/// Sets the highest bit of each byte of `bytes` that can't be in a string as it is, and clears all other bits.
///
/// [`marks_from_the_first`] takes fewer steps, but only its first mark is reliable. Here they are all right, because
/// nothing carries from one byte into the next. The highest bit of each byte is left out of the sums, which then stay
/// below 0x100.
#[inline]
fn marks(bytes: [u8; 8]) -> u64 {
    let word = u64::from_le_bytes(bytes);
    // The first sum sets the highest bit of a byte that is more than 0x20 once its bit 0x02 is flipped, which turns the
    // quotation mark into 0x20. The second one sets it for every byte that isn't a backslash. Bytes from 0x80 on
    // already have it in `word`.
    let above_the_quote = ((word ^ (LOW * 0x02)) & !HIGH) + LOW * 0x5f;
    let no_solidus = ((word ^ (LOW * 0x5c)) & !HIGH) + LOW * 0x7f;
    !(above_the_quote & no_solidus | word) & HIGH
}

/// Returns how often the byte `fill` comes at the start of `block`.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[expect(clippy::inline_always, reason = "a call from the loop of the parser would spill its registers")]
#[inline(always)]
pub(crate) fn repeated(block: &[u8; 16], fill: u8) -> usize {
    block.iter().take_while(|&&byte| byte == fill).count()
}
