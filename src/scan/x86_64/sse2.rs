//! The kernels for SSE2, which every `x86_64` has.
//!
//! If you flip its bit 0x02, the quotation mark, 0x22, comes right after the control characters, so one comparison
//! finds both. SSE2 only compares bytes as signed numbers, but it does have the minimum of unsigned ones. A byte is at
//! most 0x20 if its minimum with 0x20 is the byte itself.

use crate::scan::{stops::Stops, structure::Marks};
use core::{
    arch::x86_64::{__m128i, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_min_epu8, _mm_movemask_epi8, _mm_or_si128, _mm_set1_epi8, _mm_xor_si128},
    ptr,
};

/// The number of bits that a byte has in the marks.
pub(crate) const WIDTH: usize = 1;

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
pub(crate) fn stop_in_32(block: &[u8; 32]) -> Option<usize> {
    let ([low, high], []) = block.as_chunks::<16>() else { return Some(0) };
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let low = unsafe { marks(low) };
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    let high = unsafe { marks(high) };
    let marks = low | high << 16;
    (marks != 0).then(|| marks.trailing_zeros() as usize)
}

/// Like [`stop_in_block`], for 64 bytes, with a single test for all of them.
#[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
#[inline]
pub(crate) fn stop_in_64(block: &[u8; 64]) -> Option<usize> {
    // SAFETY: `scan` declares this module only for targets that have SSE2.
    if !unsafe { has_stop(in_four(block)) } {
        return None;
    }
    let ([low, high], []) = block.as_chunks::<32>() else { return Some(0) };
    stop_in_32(low).or_else(|| stop_in_32(high).map(|position| 32 + position))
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

/// Marks each byte that can't be in a string as it is. Every byte has one bit, and the first byte has the lowest one.
#[inline]
#[target_feature(enable = "sse2")]
fn marks(block: &[u8; 16]) -> u32 {
    let bytes = load(block);
    let quote_or_control = at_most_the_quote(turned(bytes));
    let solidus = _mm_cmpeq_epi8(bytes, _mm_set1_epi8(b'\\'.cast_signed()));
    _mm_movemask_epi8(_mm_or_si128(quote_or_control, solidus)).cast_unsigned()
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
