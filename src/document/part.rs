//! A part of a parsed text.
//!
//! Reading a document takes a part of its text for every string, key and number. The parser has seen each of them as a
//! whole, so their borders aren't looked at again.

use core::ops::Range;

/// Returns the part of `source` in `range`.
///
/// # Safety
///
/// The range has to be in the text, and both of its ends between two characters. That holds for what a node says about a
/// string, a key or a number of the text that it was built from. Such a range goes from behind a quotation mark to the next
/// one, or over the characters of a number, and all of these are ASCII.
#[expect(unsafe_code, reason = "a look for the borders of characters reads the text twice for each string")]
#[inline]
pub(super) unsafe fn part(source: &str, range: Range<usize>) -> &str {
    debug_assert!(source.get(range.clone()).is_some(), "{range:?} is no part of the text");
    // SAFETY: the caller keeps the conditions.
    unsafe { source.get_unchecked(range) }
}
