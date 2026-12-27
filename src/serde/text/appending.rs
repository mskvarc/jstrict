//! Holds the caller's vector while a type is written into it.

use crate::serde::text::room::Room;
use alloc::vec::Vec;
use core::mem;

/// The room after the text in the caller's vector.
///
/// Dropping this gives the vector back to the caller. It has the new text if that is complete, and otherwise it has the
/// same text as before. So even a type that panics leaves no partial text in it.
pub(super) struct Appending<'v> {
    /// The caller's variable, which holds an empty vector in the meantime.
    out: &'v mut Vec<u8>,
    /// The vector, and where the text in it ends.
    pub(super) room: Room<'static>,
    /// The most bytes of text that the caller gets back.
    kept: usize,
}

impl<'v> Appending<'v> {
    /// Takes the vector from the caller.
    pub(super) fn to(out: &'v mut Vec<u8>) -> Appending<'v> {
        let kept = out.len();
        let room = Room::behind(mem::take(out));
        Appending { out, room, kept }
    }

    /// Lets the caller keep everything that was written.
    pub(super) fn keep(&mut self) {
        self.kept = usize::MAX;
    }
}

impl Drop for Appending<'_> {
    fn drop(&mut self) {
        *self.out = self.room.take_text();
        self.out.truncate(self.kept);
    }
}
