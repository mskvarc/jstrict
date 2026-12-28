//! What the parser wants to know about the bytes of a string.

/// Finds the end of a string in a block of bytes.
///
/// A stop is a byte that can't be in a string as it is: a quotation mark, a backslash or a control character (RFC 8259
/// section 7). The memory safety of the parser depends on every answer here being right, because the parser steps over
/// the bytes before a stop, or over the whole block if there is none, without a check. A zero byte is a control
/// character.
pub(crate) trait StringScan: Copy {
    /// Whether a string that is a value is read in blocks from its first byte on. Otherwise its first bytes are read in
    /// words, which is faster where a vector takes long to hand its answer to the next load, as with NEON.
    const VALUES_IN_BLOCKS: bool;

    /// Returns the position of the first stop in `block`, or `None` if there isn't one.
    fn stop_in_16(self, block: &[u8; 16]) -> Option<usize>;

    /// Returns the position of the first stop in `block`, or `None` if there isn't one.
    ///
    /// With wide vectors it looks at the whole block before it answers, because a jump on a part of it is often predicted
    /// wrong. With narrow ones that takes longer than most of these jumps.
    fn stop_in_64(self, block: &[u8; 64]) -> Option<usize>;

    /// Whether there's no stop in `block`. It takes fewer steps than looking for the first one.
    fn is_plain(self, block: &[u8; 64]) -> bool;
}
