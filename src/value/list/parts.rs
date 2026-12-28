//! The parts of a list on their way out.

use crate::value::list::{Length, List, Part};
use core::{ops::Range, slice};

/// Moves the parts out of a list, from both ends. They stay where they are until it's their turn.
pub(in crate::value) struct Parts<T: Part, L: Length = usize> {
    /// The list, which counts as empty, so that it only gives back the memory of the parts.
    list: List<T, L>,
    /// The remaining parts, as positions in the list.
    left: Range<usize>,
}

impl<T: Part, L: Length> Parts<T, L> {
    /// Starts before the first and behind the last part of `list`.
    pub(in crate::value) fn new(mut list: List<T, L>) -> Parts<T, L> {
        // After this, the parts own what is in them.
        let count = list.as_mut_slice().len();
        list.length = L::ZERO;
        Parts { list, left: 0..count }
    }

    /// Returns the remaining parts.
    #[expect(unsafe_code, reason = "the parts are behind a pointer")]
    pub(in crate::value) fn as_slice(&self) -> &[T] {
        // SAFETY: the list had more parts than `left.start`, or as many.
        let first = unsafe { self.list.items.as_ptr().add(self.left.start) };
        // SAFETY: the parts in `left` haven't been moved out, and the list keeps their memory.
        unsafe { slice::from_raw_parts(first, self.left.len()) }
    }

    /// Moves out the part at `position`.
    ///
    /// # Safety
    ///
    /// The position has just been taken out of `left`.
    #[expect(unsafe_code, reason = "a part leaves the list without a drop")]
    #[inline]
    unsafe fn take(&self, position: usize) -> T {
        // SAFETY: the positions of `left` are those of parts of the list.
        let part = unsafe { self.list.items.as_ptr().add(position) };
        // SAFETY: the caller takes each position out of `left` once, and nobody reads the part after that.
        unsafe { part.read() }
    }

    /// Moves out the first part.
    #[expect(unsafe_code, reason = "a part leaves the list without a drop")]
    #[inline]
    pub(in crate::value) fn next(&mut self) -> Option<T> {
        let position = self.left.next()?;
        // SAFETY: that's where the position comes from.
        Some(unsafe { self.take(position) })
    }

    /// Moves out the last part.
    #[expect(unsafe_code, reason = "a part leaves the list without a drop")]
    #[inline]
    pub(in crate::value) fn next_back(&mut self) -> Option<T> {
        let position = self.left.next_back()?;
        // SAFETY: that's where the position comes from.
        Some(unsafe { self.take(position) })
    }
}

impl<T: Part, L: Length> Clone for Parts<T, L> {
    fn clone(&self) -> Parts<T, L> {
        Parts::new(List::from_vec(self.as_slice().to_vec()))
    }
}

impl<T: Part, L: Length> Drop for Parts<T, L> {
    fn drop(&mut self) {
        while let Some(part) = self.next() {
            drop(part);
        }
    }
}
