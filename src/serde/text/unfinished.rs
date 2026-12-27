//! Makes sure that a part of the text is either there as a whole or not at all.
//!
//! An error returns to the code that writes the part, and that code removes the text again. A panic doesn't return
//! there, and a type further up can catch it and carry on with the next part.

use crate::{error::Error, serde::text::room::Room};
use core::mem;
use serde_core::ser::Error as _;

/// A part while a type is writing it. If the type panics, this gets dropped, and the text ends where the part started.
pub(super) struct Unfinished<'r, 'o> {
    /// Where the text goes.
    room: &'r mut Room<'o>,
    /// Where the part starts.
    start: u64,
}

impl<'r, 'o> Unfinished<'r, 'o> {
    /// Creates a part that starts at `start` in `room`.
    #[inline]
    pub(super) fn at(room: &'r mut Room<'o>, start: u64) -> Unfinished<'r, 'o> {
        Unfinished { room, start }
    }

    /// Returns the room to write the part into.
    #[inline]
    pub(super) fn room(&mut self) -> &mut Room<'o> {
        self.room
    }

    /// Leaves the text as it is, because the type has returned.
    #[inline]
    pub(super) fn finish(self) {
        mem::forget(self);
    }
}

impl Drop for Unfinished<'_, '_> {
    #[inline]
    fn drop(&mut self) {
        take_back_after_a_panic(self.room, self.start);
    }
}

/// Removes a part that has panicked.
///
/// This doesn't take the [`Unfinished`] itself, because the compiler would then have to keep it in memory, at the cost
/// of two stores for every part.
#[cold]
#[inline(never)]
fn take_back_after_a_panic(room: &mut Room<'_>, start: u64) {
    room.take_back(start, &Error::custom("a type panicked while it was written"));
}
