//! The text of a string while its escapes are decoded.

#![expect(clippy::inline_always, reason = "they are part of a function that is compiled for a level")]

use crate::memory::{self, NoMemory};
use alloc::{string::String, vec::Vec};
use core::mem::MaybeUninit;

/// The bytes that are written at once.
const STEP: usize = 16;

/// Receives a string while its escapes are decoded.
pub(in crate::parse) trait Receive {
    /// Adds the first `length` bytes of `block`. Fails if there's no memory for them.
    fn push(&mut self, block: &[u8; STEP], length: usize) -> Result<(), NoMemory>;

    /// Ends the string.
    ///
    /// # Safety
    ///
    /// The bytes that count are UTF-8.
    #[expect(unsafe_code, reason = "only the caller knows that the bytes are characters")]
    unsafe fn finish(self);
}

/// Receives a string that nobody needs.
pub(in crate::parse) struct Nobody;

impl Receive for Nobody {
    #[inline(always)]
    fn push(&mut self, _: &[u8; STEP], _: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[expect(unsafe_code, reason = "the trait asks for it")]
    #[inline(always)]
    unsafe fn finish(self) {}
}

/// Appends a string to a text, 16 bytes at a time.
///
/// It writes whole blocks after the end of the text, of which only the first bytes may count, and the next block
/// overwrites the rest. The text doesn't get longer until [`finish`](Unescaped::finish).
pub(in crate::parse) struct Unescaped<'t> {
    /// The bytes of the text. They are only changed after its end.
    bytes: &'t mut Vec<u8>,
    /// The number of bytes after the end that count already. All of them are initialized.
    added: usize,
}

impl<'t> Unescaped<'t> {
    /// Appends `start` to `text`, and the rest of the string is going to follow it. Fails if there's no memory for it.
    ///
    /// # Safety
    ///
    /// `start` is UTF-8.
    #[expect(unsafe_code, reason = "a `String` has no safe way to write after its end")]
    pub(in crate::parse) unsafe fn new(text: &'t mut String, start: &[u8]) -> Result<Unescaped<'t>, NoMemory> {
        // SAFETY: only UTF-8 is ever added to the bytes, by this function and by `finish`, and the callers of both have
        // made sure of it. So the text is UTF-8 whenever somebody else looks at it.
        let bytes = unsafe { text.as_mut_vec() };
        memory::reserve(bytes, start.len() + 2 * STEP)?;
        bytes.extend_from_slice(start);
        Ok(Unescaped { bytes, added: 0 })
    }

    /// Makes room for more blocks, and keeps the bytes that count.
    #[expect(unsafe_code, reason = "a list only keeps what is part of it when it grows")]
    #[cold]
    #[inline(never)]
    fn grow(&mut self) -> Result<(), NoMemory> {
        let length = self.bytes.len();
        // SAFETY: `push` has initialized every byte that counts. They stop being part of the text again below, and
        // nothing looks at it before that.
        unsafe { self.bytes.set_len(length + self.added) };
        let grown = memory::reserve(self.bytes, 4 * STEP);
        self.bytes.truncate(length);
        grown
    }
}

impl Receive for Unescaped<'_> {
    #[inline(always)]
    fn push(&mut self, block: &[u8; STEP], length: usize) -> Result<(), NoMemory> {
        let added = self.added;
        if self.bytes.capacity() - self.bytes.len() < added + STEP {
            self.grow()?;
        }
        if let Some(room) = self.bytes.spare_capacity_mut().get_mut(added..).and_then(|room| room.first_chunk_mut()) {
            *room = block.map(MaybeUninit::new);
            self.added = added + length.min(STEP);
        }
        Ok(())
    }

    #[expect(unsafe_code, reason = "only the caller knows that the bytes are characters")]
    #[inline(always)]
    unsafe fn finish(self) {
        let length = self.bytes.len() + self.added;
        // SAFETY: `push` has initialized every byte that counts, and the caller has made sure that they are UTF-8.
        unsafe { self.bytes.set_len(length) };
    }
}
