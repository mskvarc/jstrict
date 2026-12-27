//! Compares two short texts.
//!
//! `==` of `str` calls a function that's made for texts of any length. Most keys and strings in JSON have 4 to 16
//! bytes. Two words that may overlap cover those, and comparing the words saves the call.

/// Whether two texts are the same.
#[inline]
pub(crate) fn is_same(left: &str, right: &str) -> bool {
    has_same_bytes(left.as_bytes(), right.as_bytes())
}

/// Like [`is_same`], for the bytes of two texts.
#[inline]
pub(crate) fn has_same_bytes(left: &[u8], right: &[u8]) -> bool {
    match left.len() {
        len if len != right.len() => false,
        17..=32 => has_same_ends::<16>(left, right),
        8..=16 => has_same_ends::<8>(left, right),
        4..=7 => has_same_ends::<4>(left, right),
        0..=3 | 33.. => left == right,
    }
}

/// Whether two texts have the same `N` bytes at the start and at the end.
#[inline]
fn has_same_ends<const N: usize>(left: &[u8], right: &[u8]) -> bool {
    left.first_chunk::<N>() == right.first_chunk::<N>() && left.last_chunk::<N>() == right.last_chunk::<N>()
}
