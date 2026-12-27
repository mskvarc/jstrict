//! Scans eight bytes as one number, in which the first byte is the lowest.

/// The lowest bit of each byte.
pub(super) const LOW: u64 = 0x0101_0101_0101_0101;
/// The highest bit of each byte.
pub(super) const HIGH: u64 = LOW << 7;

/// Returns the position in `bytes` of the first byte that can't be in a string as it is: a quotation mark, a backslash
/// or a control character (RFC 8259 section 7). Returns `None` only if there isn't one.
///
/// The memory safety of the parser depends on this being right, because the parser steps over the bytes before the
/// position, or over all eight, without a check. A zero byte is a control character.
#[inline]
pub(crate) fn stop(bytes: [u8; 8]) -> Option<usize> {
    let marks = marks_from_the_first(bytes);
    (marks != 0).then(|| first(marks))
}

/// Finds the first byte of `bytes` that can't be in a string as it is, and marks it by its highest bit. If there's no
/// such byte, there's no mark. Marks above the first one can be wrong.
#[inline]
pub(super) fn marks_from_the_first(bytes: [u8; 8]) -> u64 {
    let word = u64::from_le_bytes(bytes);
    // The quotation mark is 0x22. If you flip its bit 0x02 it's 0x20, right after the control characters, which stay
    // below that. Of the bytes below 0x80, only these are then below 0x21, and only they get their highest bit from the
    // subtraction. It may borrow from the byte above one of them, so a mark above the first one can be wrong.
    let quote_or_control = (word ^ (LOW * 0x02)).wrapping_sub(LOW * 0x21);
    let solidus = (word ^ (LOW * 0x5c)).wrapping_sub(LOW);
    (quote_or_control | solidus) & !word & HIGH
}

/// Returns the position of the first byte whose highest bit is set in `marks`, or 8 if there isn't one.
#[inline]
pub(super) fn first(marks: u64) -> usize {
    marks.trailing_zeros() as usize / 8
}
