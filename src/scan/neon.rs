//! The kernel for the vectors of `aarch64`.
//!
//! [`flags`] finds the bytes that can't be in a string as they are, and the rest turns that into an answer. NEON has no
//! instruction that takes one bit of each byte, so the flags of a block are narrowed to half their width, which leaves
//! four bits for each byte.

use crate::scan::{
    level::{Level, Task},
    stops::Stops,
    strings::StringScan,
    structure::{Marks, StructureScan},
};
use core::arch::aarch64::{
    uint8x16_t,
    vandq_u8,
    vceqq_u8,
    vcgeq_u8,
    vcleq_u8,
    vcombine_u64,
    vcreate_u64,
    vdupq_n_u8,
    vdupq_n_u16,
    vdupq_n_u32,
    vdupq_n_u64,
    veorq_u8,
    vget_lane_u64,
    vgetq_lane_u64,
    vld1q_u8,
    vmaxvq_u8,
    vminq_u8,
    vmulq_u8,
    vmulq_u16,
    vmulq_u32,
    vmvnq_u8,
    vorrq_u8,
    vpaddlq_u8,
    vpaddlq_u16,
    vpaddlq_u32,
    vpaddq_u8,
    vreinterpret_u64_u8,
    vreinterpretq_u8_u16,
    vreinterpretq_u8_u64,
    vreinterpretq_u16_u8,
    vreinterpretq_u16_u32,
    vreinterpretq_u32_u64,
    vreinterpretq_u64_u8,
    vshrn_n_u16,
};

/// The number of bits that a byte has in the marks.
pub(crate) const WIDTH: usize = 4;

/// The level of a CPU with NEON. Every target of this module has it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Neon;

impl Level for Neon {
    #[inline(never)]
    fn run<T: Task>(self, task: T) -> T::Answer {
        task.at(self)
    }
}

/// `marks` marks each byte that [`StringScan`] calls a stop and no other, and the lowest mark belongs to the first one.
impl StringScan for Neon {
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

    #[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
    #[inline]
    fn is_plain(self, block: &[u8; 64]) -> bool {
        // SAFETY: `scan` declares this module only for targets that have NEON.
        !unsafe { has_stop(in_four(block)) }
    }
}

/// Returns the integers whose eight digits have the bytes of `first` and of `second`, as `digits` explains.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn two_integers(first: u64, second: u64) -> (u64, u64) {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    unsafe { integers_of_words(first, second) }
}

/// The body of [`two_integers`].
#[inline]
#[target_feature(enable = "neon")]
fn integers_of_words(first: u64, second: u64) -> (u64, u64) {
    integers(vreinterpretq_u8_u64(vcombine_u64(vcreate_u64(first), vcreate_u64(second))))
}

/// Returns the integers of eight digits each. Each step multiplies every other number and adds it to its neighbour.
#[inline]
#[target_feature(enable = "neon")]
fn integers(digits: uint8x16_t) -> (u64, u64) {
    let pairs = vpaddlq_u8(vmulq_u8(digits, vreinterpretq_u8_u16(vdupq_n_u16(10 + (1 << 8)))));
    let fours = vpaddlq_u16(vmulq_u16(pairs, vreinterpretq_u16_u32(vdupq_n_u32(100 + (1 << 16)))));
    let eights = vpaddlq_u32(vmulq_u32(fours, vreinterpretq_u32_u64(vdupq_n_u64(10_000 + (1 << 32)))));
    (vgetq_lane_u64::<0>(eights), vgetq_lane_u64::<1>(eights))
}

/// Returns the integer whose digits are the last ones of `block`, as many as `used` has bytes that are set. It's a block of
/// [`LAST_BYTES`](crate::scan::digits::LAST_BYTES).
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn last_integer(block: &[u8; 16], used: &[u8; 16]) -> u64 {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    unsafe { integer_at_the_end(block, used) }
}

/// The body of [`last_integer`].
#[inline]
#[target_feature(enable = "neon")]
fn integer_at_the_end(block: &[u8; 16], used: &[u8; 16]) -> u64 {
    let (first, last) = integers(values(block, used));
    first * 100_000_000 + last
}

/// Returns the values of the digits in `block` that `used` has, and zeros for all others.
#[inline]
#[target_feature(enable = "neon")]
fn values(block: &[u8; 16], used: &[u8; 16]) -> uint8x16_t {
    vandq_u8(veorq_u8(load(block), vdupq_n_u8(b'0')), load(used))
}

/// Returns how many digits `block` starts with.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn digits_in_block(block: &[u8; 16]) -> usize {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    unsafe { count_digits(block) }
}

/// The body of [`digits_in_block`]. A digit has a value below 10, and every other byte has a larger one.
#[inline]
#[target_feature(enable = "neon")]
fn count_digits(block: &[u8; 16]) -> usize {
    let others = vcgeq_u8(veorq_u8(load(block), vdupq_n_u8(b'0')), vdupq_n_u8(10));
    let marks = narrow(others);
    marks.trailing_zeros() as usize / WIDTH
}

/// Returns the position in `block` of the first byte that can't be in a string as it is: a quotation mark, a backslash
/// or a control character (RFC 8259 section 7). Returns `None` only if there isn't one.
///
/// The memory safety of the parser depends on this being right, because the parser steps over the bytes before the
/// position, or over all 16, without a check. [`flags`] marks each of these bytes and no other, and the lowest mark
/// belongs to the first one.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stop_in_block(block: &[u8; 16]) -> Option<usize> {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    let marks = unsafe { marks(block) };
    (marks != 0).then(|| marks.trailing_zeros() as usize / WIDTH)
}

impl StructureScan for Neon {
    #[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
    #[inline]
    fn marks_in_64(self, block: &[u8; 64]) -> Marks {
        // SAFETY: `scan` declares this module only for targets that have NEON.
        unsafe { structure(in_four(block)) }
    }
}

/// Splits 64 bytes into four blocks.
#[inline]
fn in_four(block: &[u8; 64]) -> &[[u8; 16]; 4] {
    const NOTHING: &[[u8; 16]; 4] = &[[0; 16]; 4];
    let (blocks, _) = block.as_chunks::<16>();
    blocks.first_chunk().unwrap_or(NOTHING)
}

/// Returns the positions in `block` of all the bytes of which [`stop_in_block`] finds the first.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stops_in_block(block: &[u8; 16]) -> Stops<WIDTH> {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    let marks = unsafe { marks(block) };
    Stops::new(marks)
}

/// Returns the same positions for each of four blocks, or `None` if there are none in any of them, which takes only one
/// test.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stops_in_blocks(blocks: &[[u8; 16]; 4]) -> Option<[Stops<WIDTH>; 4]> {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    let marks = unsafe { marks_in_blocks(blocks) };
    marks.map(|marks| marks.map(Stops::new))
}

/// Whether one of the bytes of `block` that `mask` keeps can't be in a string as it is. A mask has all bits of a byte or
/// none. The block has 16 to 32 bytes.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn has_stop_within<const N: usize>(block: &[u8; N], mask: &[u8; N]) -> bool {
    let (Some(ends), Some(masks)) = (ends(block), ends(mask)) else { return true };
    // SAFETY: `scan` declares this module only for targets that have NEON.
    unsafe { has_kept_stop(ends, masks) }
}

/// Returns the first and the last 16 bytes.
#[inline]
fn ends<const N: usize>(block: &[u8; N]) -> Option<[&[u8; 16]; 2]> {
    Some([block.first_chunk()?, block.last_chunk()?])
}

/// Whether one of the bytes of the blocks that their masks keep can't be in a string as it is.
#[inline]
#[target_feature(enable = "neon")]
fn has_kept_stop([first, last]: [&[u8; 16]; 2], [first_mask, last_mask]: [&[u8; 16]; 2]) -> bool {
    let first = vandq_u8(flags(first), load(first_mask));
    let last = vandq_u8(flags(last), load(last_mask));
    vmaxvq_u8(vorrq_u8(first, last)) != 0
}

/// Marks each byte that can't be in a string as it is. Every byte has four bits, and the first byte has the lowest
/// ones.
#[inline]
#[target_feature(enable = "neon")]
fn marks(block: &[u8; 16]) -> u64 {
    narrow(flags(block))
}

/// Whether one of the 64 bytes can't be in a string as it is.
///
/// Take four bytes, one from each block, and flip the bit 0x02 of each. One of them is a quotation mark or a control
/// character exactly when the smallest result is at most 0x20. So a single comparison covers these in all four blocks.
#[inline]
#[target_feature(enable = "neon")]
fn has_stop(blocks: &[[u8; 16]; 4]) -> bool {
    let bytes = blocks.each_ref().map(|block| load(block));
    let [first, second, third, fourth] = bytes.map(|bytes| veorq_u8(bytes, vdupq_n_u8(0x02)));
    let least = vminq_u8(vminq_u8(first, second), vminq_u8(third, fourth));
    let [first, second, third, fourth] = bytes.map(|bytes| vceqq_u8(bytes, vdupq_n_u8(b'\\')));
    let solidus = vorrq_u8(vorrq_u8(first, second), vorrq_u8(third, fourth));
    vmaxvq_u8(vorrq_u8(vcleq_u8(least, vdupq_n_u8(0x20)), solidus)) != 0
}

/// Marks the bytes of the four blocks that [`Marks`] names.
#[inline]
#[target_feature(enable = "neon")]
fn structure(blocks: &[[u8; 16]; 4]) -> Marks {
    let bytes = blocks.each_ref().map(|block| load(block));
    // This turns `[` into `{` and `]` into `}`, and no other byte into one of the two.
    let brackets = bytes.map(|bytes| vorrq_u8(bytes, vdupq_n_u8(0x20)));
    Marks {
        quotes: gathered(bytes.map(|bytes| vceqq_u8(bytes, vdupq_n_u8(b'"')))),
        backslashes: gathered(bytes.map(|bytes| vceqq_u8(bytes, vdupq_n_u8(b'\\')))),
        opening: gathered(brackets.map(|bytes| vceqq_u8(bytes, vdupq_n_u8(b'{')))),
        closing: gathered(brackets.map(|bytes| vceqq_u8(bytes, vdupq_n_u8(b'}')))),
    }
}

/// Turns the flags of four blocks into one bit for each byte. The first byte has the lowest one. A byte of the flags has
/// all of its bits set or none.
///
/// Each flag keeps the bit of its own position among eight bytes. The sums of neighbours then gather eight of these bits
/// into one byte, and no two of them are the same.
#[expect(unsafe_code, reason = "the load of a vector takes a pointer")]
#[inline]
#[target_feature(enable = "neon")]
fn gathered(flags: [uint8x16_t; 4]) -> u64 {
    const BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    // SAFETY: the array has the 16 bytes that are read, and the load doesn't need any alignment.
    let bits = unsafe { vld1q_u8(BITS.as_ptr()) };
    let [first, second, third, fourth] = flags.map(|flags| vandq_u8(flags, bits));
    let (low, high) = (vpaddq_u8(first, second), vpaddq_u8(third, fourth));
    let all = vpaddq_u8(low, high);
    vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(all, all)))
}

/// Returns the marks of each of four blocks, or `None` if there are none in any of them.
#[inline]
#[target_feature(enable = "neon")]
fn marks_in_blocks(blocks: &[[u8; 16]; 4]) -> Option<[u64; 4]> {
    let [first, second, third, fourth] = blocks;
    let (first, second, third, fourth) = (flags(first), flags(second), flags(third), flags(fourth));
    let all = vorrq_u8(vorrq_u8(first, second), vorrq_u8(third, fourth));
    (vmaxvq_u8(all) != 0).then(|| [narrow(first), narrow(second), narrow(third), narrow(fourth)])
}

/// Sets all bits of each byte that can't be in a string as it is, and clears the others.
///
/// If you flip its bit 0x02, the quotation mark, 0x22, comes right after the control characters, so one comparison
/// finds both.
#[inline]
#[target_feature(enable = "neon")]
fn flags(block: &[u8; 16]) -> uint8x16_t {
    let bytes = load(block);
    let quote_or_control = vcleq_u8(veorq_u8(bytes, vdupq_n_u8(0x02)), vdupq_n_u8(0x20));
    let solidus = vceqq_u8(bytes, vdupq_n_u8(b'\\'));
    vorrq_u8(quote_or_control, solidus)
}

/// Loads the bytes of a block.
#[expect(unsafe_code, reason = "the load of a vector takes a pointer")]
#[inline]
#[target_feature(enable = "neon")]
fn load(block: &[u8; 16]) -> uint8x16_t {
    // SAFETY: the block has the 16 bytes that are read, and the load doesn't need any alignment.
    unsafe { vld1q_u8(block.as_ptr()) }
}

/// Keeps four bits of each byte of `flags`, in which a byte has either all of its bits set or none.
#[inline]
#[target_feature(enable = "neon")]
fn narrow(flags: uint8x16_t) -> u64 {
    let narrow = vshrn_n_u16::<4>(vreinterpretq_u16_u8(flags));
    vget_lane_u64::<0>(vreinterpret_u64_u8(narrow))
}

/// Returns how often the byte `fill` comes at the start of `block`.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[expect(clippy::inline_always, reason = "a call from the loop of the parser would spill its registers")]
#[inline(always)]
pub(crate) fn repeated(block: &[u8; 16], fill: u8) -> usize {
    // SAFETY: `scan` declares this module only for targets that have NEON.
    let others = unsafe { others(block, fill) };
    others.trailing_zeros() as usize / WIDTH
}

/// Marks each byte that isn't `fill`, as [`marks`] does it.
#[inline]
#[target_feature(enable = "neon")]
fn others(block: &[u8; 16], fill: u8) -> u64 {
    narrow(vmvnq_u8(vceqq_u8(load(block), vdupq_n_u8(fill))))
}
