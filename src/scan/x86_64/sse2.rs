//! The kernels for SSE2, which every `x86_64` has.
//!
//! If you flip its bit 0x02, the quotation mark, 0x22, comes right after the control characters, so one comparison
//! finds both. SSE2 only compares bytes as signed numbers. The kernels for 16 bytes flip the bit 0x80 as well, which
//! turns the order of unsigned bytes into that of signed ones. The test of 64 bytes at once needs the smallest of four
//! bytes, and SSE2 has the minimum of unsigned bytes only: a byte is at most 0x20 if its minimum with 0x20 is the byte
//! itself.

use crate::scan::{stops::Stops, structure::Marks};
use core::{
    arch::x86_64::{
        __m128i,
        _mm_add_epi16,
        _mm_adds_epu8,
        _mm_and_si128,
        _mm_cmpeq_epi8,
        _mm_cmpgt_epi8,
        _mm_cvtsi128_si64,
        _mm_loadu_si128,
        _mm_madd_epi16,
        _mm_min_epu8,
        _mm_movemask_epi8,
        _mm_mullo_epi16,
        _mm_or_si128,
        _mm_packs_epi32,
        _mm_set_epi64x,
        _mm_set1_epi8,
        _mm_set1_epi16,
        _mm_set1_epi32,
        _mm_srli_epi16,
        _mm_sub_epi8,
        _mm_xor_si128,
    },
    ptr,
};

/// The number of bits that a byte has in the marks.
pub(crate) const WIDTH: usize = 1;

/// Returns the integers whose eight digits have the bytes of `first` and of `second`, as `digits` explains.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn two_integers(first: u64, second: u64) -> (u64, u64) {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    unsafe { integers_of_words(first, second) }
}

/// The body of [`two_integers`].
#[inline]
#[target_feature(enable = "sse2")]
fn integers_of_words(first: u64, second: u64) -> (u64, u64) {
    integers(_mm_set_epi64x(second.cast_signed(), first.cast_signed()))
}

/// Returns the integers of eight digits each. Each step multiplies every other number and adds it to its neighbour.
#[inline]
#[target_feature(enable = "sse2")]
fn integers(digits: __m128i) -> (u64, u64) {
    let tens = _mm_mullo_epi16(_mm_and_si128(digits, _mm_set1_epi16(0xff)), _mm_set1_epi16(10));
    let pairs = _mm_add_epi16(tens, _mm_srli_epi16::<8>(digits));
    let fours = _mm_madd_epi16(pairs, _mm_set1_epi32(100 + (1 << 16)));
    // A sum of four digits is below 2^15, so it stays what it is in half the room.
    let eights = _mm_madd_epi16(_mm_packs_epi32(fours, fours), _mm_set1_epi32(10_000 + (1 << 16)));
    let both = _mm_cvtsi128_si64(eights).cast_unsigned();
    (both & 0xffff_ffff, both >> 32)
}

/// Returns the integer whose digits are the last ones of `block`, as many as `used` has bytes that are set. It's a block of
/// [`LAST_BYTES`](crate::scan::digits::LAST_BYTES).
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn last_integer(block: &[u8; 16], used: &[u8; 16]) -> u64 {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    unsafe { integer_at_the_end(block, used) }
}

/// The body of [`last_integer`].
#[inline]
#[target_feature(enable = "sse2")]
fn integer_at_the_end(block: &[u8; 16], used: &[u8; 16]) -> u64 {
    let (first, last) = integers(values(block, used));
    first * 100_000_000 + last
}

/// Returns the values of the digits in `block` that `used` has, and zeros for all others.
#[inline]
#[target_feature(enable = "sse2")]
fn values(block: &[u8; 16], used: &[u8; 16]) -> __m128i {
    _mm_and_si128(_mm_xor_si128(load(block), _mm_set1_epi8(0x30)), load(used))
}

/// Returns how many digits `block` starts with.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn digits_in_block(block: &[u8; 16]) -> usize {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    unsafe { count_digits(block) }
}

/// The body of [`digits_in_block`]. A digit has a value below 10, so it's the only byte that stays below 0x80 when 0x76
/// is added to its value.
#[inline]
#[target_feature(enable = "sse2")]
fn count_digits(block: &[u8; 16]) -> usize {
    // The sum saturates, so a value of 0x8a or more, which would wrap, keeps its highest bit too.
    let values = _mm_sub_epi8(load(block), _mm_set1_epi8(0x30));
    let others = _mm_movemask_epi8(_mm_adds_epu8(values, _mm_set1_epi8(0x76))).cast_unsigned();
    if others == 0 { 16 } else { others.trailing_zeros() as usize }
}

/// Returns the position in `block` of the first byte that can't be in a string as it is: a quotation mark, a backslash
/// or a control character (RFC 8259 section 7). Returns `None` only if there isn't one.
///
/// The memory safety of the parser depends on this being right, because the parser steps over the bytes before the
/// position, or over all 16, without a check. [`marks`] marks each of these bytes and no other, and the lowest mark
/// belongs to the first one.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stop_in_block(block: &[u8; 16]) -> Option<usize> {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let marks = unsafe { marks(block) };
    (marks != 0).then(|| marks.trailing_zeros() as usize)
}

/// Like [`stop_in_block`], for 32 bytes, with a single test for all of them.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
fn stop_in_32(block: &[u8; 32]) -> Option<usize> {
    let ([low, high], []) = block.as_chunks::<16>() else { return Some(0) };
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let low = unsafe { marks(low) };
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let high = unsafe { marks(high) };
    let marks = low | high << 16;
    (marks != 0).then(|| marks.trailing_zeros() as usize)
}

/// Like [`stop_in_block`], for 64 bytes, with a test for each half of them.
#[inline]
pub(crate) fn stop_in_64(block: &[u8; 64]) -> Option<usize> {
    let ([low, high], []) = block.as_chunks::<32>() else { return Some(0) };
    stop_in_32(low).or_else(|| stop_in_32(high).map(|position| 32 + position))
}

/// Whether [`stop_in_64`] finds nothing in a block, which takes fewer steps.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn is_plain(block: &[u8; 64]) -> bool {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    !unsafe { has_stop(in_four(block)) }
}

/// Returns the positions in `block` of all the bytes of which [`stop_in_block`] finds the first.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stops_in_block(block: &[u8; 16]) -> Stops<WIDTH> {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let marks = unsafe { marks(block) };
    Stops::new(u64::from(marks))
}

/// Returns the same positions for each of four blocks, or `None` if there are none in any of them, which takes only one
/// test.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stops_in_blocks(blocks: &[[u8; 16]; 4]) -> Option<[Stops<WIDTH>; 4]> {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let has_stop = unsafe { has_stop(blocks) };
    has_stop.then(|| blocks.each_ref().map(stops_in_block))
}

/// Whether one of the bytes of `block` that `mask` keeps can't be in a string as it is. A mask has all bits of a byte or
/// none. The block has 16 to 32 bytes.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn has_stop_within<const N: usize>(block: &[u8; N], mask: &[u8; N]) -> bool {
    let (Some(ends), Some(masks)) = (ends(block), ends(mask)) else { return true };
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    unsafe { has_kept_stop(ends, masks) }
}

/// Returns the first and the last 16 bytes.
#[inline]
fn ends<const N: usize>(block: &[u8; N]) -> Option<[&[u8; 16]; 2]> {
    Some([block.first_chunk()?, block.last_chunk()?])
}

/// Whether one of the bytes of the blocks that their masks keep can't be in a string as it is.
#[inline]
#[target_feature(enable = "sse2")]
fn has_kept_stop([first, last]: [&[u8; 16]; 2], [first_mask, last_mask]: [&[u8; 16]; 2]) -> bool {
    let first = _mm_and_si128(flags(first), load(first_mask));
    let last = _mm_and_si128(flags(last), load(last_mask));
    _mm_movemask_epi8(_mm_or_si128(first, last)) != 0
}

/// Marks each byte that can't be in a string as it is. Every byte has one bit, and the first byte has the lowest one.
#[inline]
#[target_feature(enable = "sse2")]
fn marks(block: &[u8; 16]) -> u32 {
    _mm_movemask_epi8(flags(block)).cast_unsigned()
}

/// Sets all bits of each byte that can't be in a string as it is, and clears the others.
#[inline]
#[target_feature(enable = "sse2")]
fn flags(block: &[u8; 16]) -> __m128i {
    let bytes = load(block);
    // The bit 0x02 puts the quotation mark right after the control characters. The bit 0x80 turns the order of
    // unsigned bytes into that of signed ones, which is the only one that SSE2 compares. So a byte is a quotation mark
    // or a control character exactly when the byte with both bits flipped is less than 0xa1 as a signed number.
    let flipped = _mm_xor_si128(bytes, _mm_set1_epi8(0x82_u8.cast_signed()));
    let quote_or_control = _mm_cmpgt_epi8(_mm_set1_epi8(0xa1_u8.cast_signed()), flipped);
    let solidus = _mm_cmpeq_epi8(bytes, _mm_set1_epi8(b'\\'.cast_signed()));
    _mm_or_si128(quote_or_control, solidus)
}

/// Whether one of the 64 bytes can't be in a string as it is.
///
/// Take four bytes, one from each block, and flip the bit 0x02 of each. One of them is a quotation mark or a control
/// character exactly when the smallest result is at most 0x20. So a single comparison covers these in all four blocks.
#[inline]
#[target_feature(enable = "sse2")]
fn has_stop(blocks: &[[u8; 16]; 4]) -> bool {
    let bytes = blocks.each_ref().map(|block| load(block));
    let [first, second, third, fourth] = bytes.map(|bytes| turned(bytes));
    let least = _mm_min_epu8(_mm_min_epu8(first, second), _mm_min_epu8(third, fourth));
    let [first, second, third, fourth] = bytes.map(|bytes| _mm_cmpeq_epi8(bytes, _mm_set1_epi8(b'\\'.cast_signed())));
    let solidus = _mm_or_si128(_mm_or_si128(first, second), _mm_or_si128(third, fourth));
    _mm_movemask_epi8(_mm_or_si128(at_most_the_quote(least), solidus)) != 0
}

/// Marks the bytes of the four blocks that [`Marks`] names.
#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn structure(blocks: &[[u8; 16]; 4]) -> Marks {
    let bytes = blocks.each_ref().map(|block| load(block));
    // This turns `[` into `{` and `]` into `}`, and no other byte into one of the two.
    let brackets = bytes.map(|bytes| _mm_or_si128(bytes, _mm_set1_epi8(0x20)));
    Marks {
        quotes: equal(bytes, b'"'),
        backslashes: equal(bytes, b'\\'),
        opening: equal(brackets, b'{'),
        closing: equal(brackets, b'}'),
    }
}

/// Marks each byte of the four blocks that is `byte`. Every byte has one bit, and the first byte has the lowest one.
#[inline]
#[target_feature(enable = "sse2")]
fn equal(blocks: [__m128i; 4], byte: u8) -> u64 {
    let marks = blocks.map(|block| _mm_movemask_epi8(_mm_cmpeq_epi8(block, _mm_set1_epi8(byte.cast_signed()))).cast_unsigned());
    let [first, second, third, fourth] = marks.map(u64::from);
    first | second << 16 | third << 32 | fourth << 48
}

/// Splits 64 bytes into four blocks.
#[inline]
pub(crate) fn in_four(block: &[u8; 64]) -> &[[u8; 16]; 4] {
    const NOTHING: &[[u8; 16]; 4] = &[[0; 16]; 4];
    let (blocks, _) = block.as_chunks::<16>();
    blocks.first_chunk().unwrap_or(NOTHING)
}

/// Loads the bytes of a block.
#[expect(unsafe_code, reason = "the load of a vector takes a pointer")]
#[inline]
#[target_feature(enable = "sse2")]
fn load(block: &[u8; 16]) -> __m128i {
    // SAFETY: the block has the 16 bytes that are read, and the load doesn't need any alignment.
    unsafe { _mm_loadu_si128(ptr::from_ref(block).cast()) }
}

/// Flips the bit 0x02 of each byte.
#[inline]
#[target_feature(enable = "sse2")]
fn turned(bytes: __m128i) -> __m128i {
    _mm_xor_si128(bytes, _mm_set1_epi8(0x02))
}

/// Sets all bits of each byte of `turned` that is at most 0x20, which is what the quotation mark turns into, and clears
/// the others.
#[inline]
#[target_feature(enable = "sse2")]
fn at_most_the_quote(turned: __m128i) -> __m128i {
    _mm_cmpeq_epi8(_mm_min_epu8(turned, _mm_set1_epi8(0x20)), turned)
}

/// Returns how often the byte `fill` comes at the start of `block`.
///
/// The memory safety of the parser depends on this being right, because the parser steps over that many bytes without a
/// check.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[expect(clippy::inline_always, reason = "a call from the loop of the parser would spill its registers")]
#[inline(always)]
pub(crate) fn repeated(block: &[u8; 16], fill: u8) -> usize {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let same = unsafe { marks_of(block, fill) };
    (!same).trailing_zeros() as usize
}

/// Marks each byte that is `fill`. The bits above the lowest 16 are clear.
#[inline]
#[target_feature(enable = "sse2")]
fn marks_of(block: &[u8; 16], fill: u8) -> u32 {
    _mm_movemask_epi8(_mm_cmpeq_epi8(load(block), _mm_set1_epi8(fill.cast_signed()))).cast_unsigned()
}
