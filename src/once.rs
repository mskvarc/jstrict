//! A value that's made at most once, behind a shared reference.
//!
//! The standard library has `OnceLock` for this, but `alloc` has nothing like it. Here nobody ever waits. If several
//! threads make the value at the same time, the first one that's done hands in its own, and the others drop theirs and
//! take that one. So making a value twice must not matter, and it doesn't for anything that's computed from data that
//! never changes.

#[cfg(test)]
mod tests;

use crate::memory::{self, NoMemory};
use alloc::boxed::Box;
use core::{
    marker::PhantomData,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

/// A value that may not have been made yet.
///
/// All methods ask for a type that's `Send` and `Sync`, because one thread can make the value, another one read it and
/// a third one drop it.
pub(crate) struct Once<T> {
    /// The value in a block of its own, or null. It changes from null to a block that this owns, and after that at most to
    /// another one, if `store` can't do better. The first one then stays allocated.
    made: AtomicPtr<[T; 1]>,
    /// It owns a `T`, although a pointer doesn't say so.
    owned: PhantomData<T>,
}

impl<T> Once<T> {
    /// Creates one whose value hasn't been made yet.
    pub(crate) const fn new() -> Once<T> {
        Once {
            made: AtomicPtr::new(ptr::null_mut()),
            owned: PhantomData,
        }
    }
}

impl<T: Send + Sync> Once<T> {
    /// Returns the value, or `None` if it hasn't been made yet.
    #[expect(unsafe_code, reason = "the block is behind a pointer that threads share")]
    #[inline]
    pub(crate) fn get(&self) -> Option<&T> {
        let made = self.made.load(Ordering::Acquire);
        // SAFETY: the pointer is null or comes from `Box::into_raw` in `get_or_make`, and `store` stored it with `Release` after
        // the value was complete, and the load above has seen that. A block that was stored is only freed by `drop`, which nobody can call as
        // long as `self` is borrowed, and until then nothing changes it or borrows it mutably.
        let block = unsafe { made.as_ref() };
        block.map(|[value]| value)
    }

    /// Returns the value, and makes it first if nobody has. Fails if `make` does or if there's no memory for the block. In
    /// that case the next call tries again.
    pub(crate) fn get_or_make(&self, make: impl FnOnce() -> Result<T, NoMemory>) -> Result<&T, NoMemory> {
        if let Some(value) = self.get() {
            return Ok(value);
        }
        let block = Box::into_raw(memory::one(make()?)?);
        if !self.store(block) {
            #[expect(unsafe_code, reason = "the block is only a pointer here")]
            // SAFETY: the pointer comes from `Box::into_raw` right above, and it was not stored, so nobody else has it.
            drop(unsafe { Box::from_raw(block) });
        }
        self.get().ok_or(NoMemory)
    }

    /// Stores a block if there's none yet, and returns whether it did.
    #[cfg(all(target_has_atomic = "ptr", not(jstrict_unshared)))]
    fn store(&self, block: *mut [T; 1]) -> bool {
        self.made.compare_exchange(ptr::null_mut(), block, Ordering::Release, Ordering::Relaxed).is_ok()
    }

    /// Stores a block if there's none yet, and returns whether it did.
    ///
    /// This target can't look at the pointer and change it in one step. If two threads get here at the same moment, both
    /// store their block. Then the first one is never freed, because somebody may already have a reference to it.
    #[cfg(not(all(target_has_atomic = "ptr", not(jstrict_unshared))))]
    fn store(&self, block: *mut [T; 1]) -> bool {
        let is_empty = self.made.load(Ordering::Relaxed).is_null();
        if is_empty {
            self.made.store(block, Ordering::Release);
        }
        is_empty
    }

    /// Returns the value for changes, or `None` if it hasn't been made yet.
    #[expect(unsafe_code, reason = "the block is behind a pointer")]
    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        // SAFETY: as in `get`, and `self` is borrowed mutably, so nobody else has a reference to the value.
        let block = unsafe { self.made.get_mut().as_mut() };
        block.map(|[value]| value)
    }
}

impl<T> Drop for Once<T> {
    #[expect(unsafe_code, reason = "the block is only a pointer here")]
    fn drop(&mut self) {
        let made = *self.made.get_mut();
        if !made.is_null() {
            // SAFETY: a pointer that isn't null comes from `Box::into_raw` in `get_or_make`, and this owns its block. Nobody has
            // a reference into it any more, because `drop` borrows `self` mutably, and it isn't freed again after this.
            drop(unsafe { Box::from_raw(made) });
        }
    }
}
