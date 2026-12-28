//! The place of an index that is built when somebody looks for a key.
//!
//! Many objects are read from start to end and never asked for a key. So a large object only has a place for its index.
//! The first lookups scan the members, and a later one builds the index and puts it there.

use crate::{index::Index, memory::NoMemory, once::Once};
use core::sync::atomic::{AtomicU32, Ordering};

/// How many lookups scan before one builds the index.
const SCANS: u32 = 2;

/// The place for the index of one object, which is in the block of the object or in a `Box`.
pub(crate) struct IndexSlot {
    /// The index, once a lookup has built it.
    index: Once<Index>,
    /// The next place in the same block, or null.
    next: *mut IndexSlot,
    /// The number of lookups that scanned. Threads that count at the same time can lose one, which doesn't matter.
    scans: AtomicU32,
}

impl IndexSlot {
    /// Creates an empty place, in front of `next`.
    pub(crate) fn new(next: *mut IndexSlot) -> IndexSlot {
        IndexSlot {
            index: Once::new(),
            next,
            scans: AtomicU32::new(0),
        }
    }

    /// Returns the next place in the same block, or null.
    pub(crate) fn next(&self) -> *mut IndexSlot {
        self.next
    }

    /// Returns the index. If there is none yet and it's time for one, `build` makes it. Returns `None` if it's too early
    /// or there's no memory, and in that case the next lookup tries again.
    #[inline]
    pub(crate) fn get(&self, build: impl FnOnce() -> Result<Index, NoMemory>) -> Option<&Index> {
        if let Some(index) = self.index.get() {
            return Some(index);
        }
        let scans = self.scans.load(Ordering::Relaxed);
        if scans < SCANS {
            self.scans.store(scans + 1, Ordering::Relaxed);
            return None;
        }
        self.fill(build)
    }

    /// Builds the index, unless another thread is faster.
    #[cold]
    #[inline(never)]
    fn fill(&self, build: impl FnOnce() -> Result<Index, NoMemory>) -> Option<&Index> {
        self.index.get_or_make(build).ok()
    }

    /// Returns the index for changes, or `None` if it hasn't been built.
    pub(crate) fn get_mut(&mut self) -> Option<&mut Index> {
        self.index.get_mut()
    }

    /// Drops the index, and starts to count again.
    pub(crate) fn clear(&mut self) {
        self.index = Once::new();
        *self.scans.get_mut() = 0;
    }
}
