//! Copies of a list: a second one that shares the parts, or one with parts of its own.

use crate::{
    block::Block,
    value::list::{FRONT, Form, Length, List, Part},
};
use alloc::vec::Vec;

impl<T: Part, L: Length> List<T, L> {
    /// Returns the number of bytes of everything in a frozen list and its block, or `None` if the list isn't frozen.
    #[expect(unsafe_code, reason = "a block has a number in front of the parts of each list")]
    #[inline]
    fn size(&self) -> Option<(usize, Block)> {
        let Form::Frozen(block) = self.form() else { return None };
        // SAFETY: `frozen` asks for these bytes, and they lie in the same allocation.
        let size = unsafe { self.items.as_ptr().byte_sub(FRONT) };
        // SAFETY: `frozen` asks for the number there. Whatever is in a block is aligned for a `usize`.
        Some((unsafe { size.cast::<usize>().read() }, block))
    }

    /// Whether a value that keeps this list should rather keep a copy, because its block is large against it.
    #[inline]
    pub(in crate::value) fn is_small(&self) -> bool {
        self.size().is_some_and(|(size, block)| block.is_large_for(size))
    }

    /// Returns the number of bytes of everything in the list, or `None` if it isn't frozen.
    pub(in crate::value) fn size_when_frozen(&self) -> Option<usize> {
        self.size().map(|(size, _)| size)
    }

    /// Guesses how many bytes a copy of the list with everything in it needs in a block.
    pub(in crate::value) fn size_of_copy(&self) -> usize {
        self.size().map_or_else(|| self.len().saturating_mul(4 * size_of::<T>()), |(size, _)| size)
    }

    /// Returns a second list with the same parts, if this one is frozen.
    pub(in crate::value) fn share(&self) -> Option<List<T, L>> {
        let Form::Frozen(block) = self.form() else { return None };
        block.share();
        Some(List { ..*self })
    }

    /// Returns a list of its own with a copy of the parts, or `None` if one of them has parts itself.
    pub(in crate::value) fn copy_of_flat_parts(&self) -> Option<List<T, L>> {
        let parts = self.as_slice();
        if parts.iter().all(Part::is_bare) {
            // A part that owns nothing is copied by its bytes, and nobody can tell the copy from a clone.
            return Some(List::from_vec(self.moved_to(Vec::new(), 0)));
        }
        parts.iter().all(Part::is_flat).then(|| List::from_vec(parts.to_vec()))
    }
}
