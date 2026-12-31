//! The kernels for a CPU with AVX2.
//!
//! They find the same bytes as those for SSE2, 32 at a time. The one for 16 bytes only differs in how its instructions
//! are encoded, which saves copies of registers. The test of 64 bytes at once has the minimum of signed bytes, which
//! SSE2 lacks, so it is one comparison of flipped bytes as well.

use crate::scan::structure::Marks;
use core::{
    arch::x86_64::{
        __m256i,
        _mm_cmpeq_epi8,
        _mm_cmpgt_epi8,
        _mm_loadu_si128,
        _mm_movemask_epi8,
        _mm_or_si128,
        _mm_set1_epi8,
        _mm_xor_si128,
        _mm256_cmpeq_epi8,
        _mm256_cmpgt_epi8,
        _mm256_loadu_si256,
        _mm256_min_epi8,
        _mm256_movemask_epi8,
        _mm256_or_si256,
        _mm256_set1_epi8,
        _mm256_xor_si256,
    },
    ptr,
};

/// Marks each byte that can't be in a string as it is. Every byte has one bit, and the first byte has the lowest one.
///
/// The bit 0x02 puts the quotation mark right after the control characters, and the bit 0x80 turns the order of unsigned
/// bytes into that of signed ones. So a byte is a quotation mark or a control character exactly when the byte with both
/// bits flipped is less than 0xa1 as a signed number, which is one comparison.
#[expect(unsafe_code, reason = "the load of a vector takes a pointer")]
#[inline]
#[target_feature(enable = "avx2")]
pub(super) fn marks_in_16(block: &[u8; 16]) -> u32 {
    // SAFETY: the block has the 16 bytes that are read, and the load doesn't need any alignment.
    let bytes = unsafe { _mm_loadu_si128(ptr::from_ref(block).cast()) };
    let flipped = _mm_xor_si128(bytes, _mm_set1_epi8(0x82_u8.cast_signed()));
    let quote_or_control = _mm_cmpgt_epi8(_mm_set1_epi8(0xa1_u8.cast_signed()), flipped);
    let solidus = _mm_cmpeq_epi8(bytes, _mm_set1_epi8(b'\\'.cast_signed()));
    _mm_movemask_epi8(_mm_or_si128(quote_or_control, solidus)).cast_unsigned()
}

/// Like [`marks_in_16`], for 32 bytes.
#[inline]
#[target_feature(enable = "avx2")]
pub(super) fn marks_in_32(block: &[u8; 32]) -> u32 {
    let bytes = load(block);
    let flipped = _mm256_xor_si256(bytes, _mm256_set1_epi8(0x82_u8.cast_signed()));
    let quote_or_control = _mm256_cmpgt_epi8(_mm256_set1_epi8(0xa1_u8.cast_signed()), flipped);
    let solidus = _mm256_cmpeq_epi8(bytes, _mm256_set1_epi8(b'\\'.cast_signed()));
    _mm256_movemask_epi8(_mm256_or_si256(quote_or_control, solidus)).cast_unsigned()
}

/// Like [`marks_in_16`], for 64 bytes.
#[inline]
#[target_feature(enable = "avx2")]
pub(super) fn marks_in_64(blocks: &[[u8; 32]; 2]) -> u64 {
    let [low, high] = blocks.each_ref().map(|block| u64::from(marks_in_32(block)));
    low | high << 32
}

/// Whether one of the 64 bytes can't be in a string as it is.
///
/// Take a byte from each block, and flip the bits 0x82 of both, as [`marks_in_16`] does. One of them is a quotation
/// mark or a control character exactly when the smaller result, as a signed number, is less than 0xa1. So a single
/// comparison covers these in both blocks.
#[inline]
#[target_feature(enable = "avx2")]
pub(super) fn has_stop(blocks: &[[u8; 32]; 2]) -> bool {
    let bytes = blocks.each_ref().map(|block| load(block));
    let [low, high] = bytes.map(|bytes| _mm256_xor_si256(bytes, _mm256_set1_epi8(0x82_u8.cast_signed())));
    let quote_or_control = _mm256_cmpgt_epi8(_mm256_set1_epi8(0xa1_u8.cast_signed()), _mm256_min_epi8(low, high));
    let [low, high] = bytes.map(|bytes| _mm256_cmpeq_epi8(bytes, _mm256_set1_epi8(b'\\'.cast_signed())));
    _mm256_movemask_epi8(_mm256_or_si256(quote_or_control, _mm256_or_si256(low, high))) != 0
}

/// Marks the bytes of the two blocks that [`Marks`] names.
#[inline]
#[target_feature(enable = "avx2")]
pub(super) fn structure(blocks: &[[u8; 32]; 2]) -> Marks {
    let bytes = blocks.each_ref().map(|block| load(block));
    // This turns `[` into `{` and `]` into `}`, and no other byte into one of the two.
    let brackets = bytes.map(|bytes| _mm256_or_si256(bytes, _mm256_set1_epi8(0x20)));
    Marks {
        quotes: equal(bytes, b'"'),
        backslashes: equal(bytes, b'\\'),
        opening: equal(brackets, b'{'),
        closing: equal(brackets, b'}'),
    }
}

/// Marks each byte of the two blocks that is `byte`. Every byte has one bit, and the first byte has the lowest one.
#[inline]
#[target_feature(enable = "avx2")]
fn equal(blocks: [__m256i; 2], byte: u8) -> u64 {
    let marks = blocks.map(|block| _mm256_movemask_epi8(_mm256_cmpeq_epi8(block, _mm256_set1_epi8(byte.cast_signed()))).cast_unsigned());
    let [low, high] = marks.map(u64::from);
    low | high << 32
}

/// Loads the bytes of a block.
#[expect(unsafe_code, reason = "the load of a vector takes a pointer")]
#[inline]
#[target_feature(enable = "avx2")]
fn load(block: &[u8; 32]) -> __m256i {
    // SAFETY: the block has the 32 bytes that are read, and the load doesn't need any alignment.
    unsafe { _mm256_loadu_si256(ptr::from_ref(block).cast()) }
}
