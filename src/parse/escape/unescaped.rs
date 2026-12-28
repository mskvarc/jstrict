//! The text of a string while its escapes are decoded.

#![expect(clippy::inline_always, reason = "they are part of a function that is compiled for a level")]

use crate::memory::{self, NoMemory};
use alloc::{string::String, vec::Vec};
use core::mem::{self, MaybeUninit};

/// The bytes that are written at once.
const STEP: usize = 16;

/// Receives a string while its escapes are decoded.
pub(in crate::parse) trait Receive {
    /// Adds the first `length` bytes of `block`. Fails if there's no memory for them.
    fn push(&mut self, block: &[u8; STEP], length: usize) -> Result<(), NoMemory>;

    /// Adds a character, which is the first `length` bytes of `character`. Fails if there's no memory for it.
    fn push_character(&mut self, character: [u8; 4], length: usize) -> Result<(), NoMemory>;

    /// Ends the string.
    ///
    /// # Safety
    ///
    /// The bytes that count are UTF-8.
    #[expect(unsafe_code, reason = "only the caller knows that the bytes are characters")]
    unsafe fn finish(self);

    /// Ends a string with a fault, of which nothing may be kept.
    fn abandon(self);
}

/// Receives a string that nobody needs.
pub(in crate::parse) struct Nobody;

impl Receive for Nobody {
    #[inline(always)]
    fn push(&mut self, _: &[u8; STEP], _: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[inline(always)]
    fn push_character(&mut self, _: [u8; 4], _: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[expect(unsafe_code, reason = "the trait asks for it")]
    #[inline(always)]
    unsafe fn finish(self) {}

    #[inline(always)]
    fn abandon(self) {}
}

/// Appends a string to a text, 16 bytes at a time.
///
/// It writes whole blocks after the end of the text, of which only the first bytes may count, and the next block
/// overwrites the rest. The text doesn't get longer until [`finish`](Unescaped::finish).
///
/// The bytes are taken out of the text for that time, so that where they are, and how many, is in registers.
pub(in crate::parse) struct Unescaped<'t> {
    /// The text, which is empty until its bytes are put back.
    text: &'t mut String,
    /// The bytes of the text. They are only changed after its end.
    bytes: Vec<u8>,
    /// The number of bytes after the end that count already. All of them are initialized.
    added: usize,
}

impl<'t> Unescaped<'t> {
    /// Appends `start` to `text`, and the rest of the string is going to follow it. Fails if there's no memory for it.
    ///
    /// # Safety
    ///
    /// `start` is UTF-8.
    #[expect(unsafe_code, reason = "only the caller knows that the bytes are characters")]
    pub(in crate::parse) unsafe fn new(text: &'t mut String, start: &[u8]) -> Result<Unescaped<'t>, NoMemory> {
        // SAFETY: the caller has made sure of it.
        let start = unsafe { str::from_utf8_unchecked(start) };
        memory::reserve(text, start.len() + 2 * STEP)?;
        text.push_str(start);
        let bytes = mem::take(text).into_bytes();
        Ok(Unescaped { text, bytes, added: 0 })
    }

    /// Returns the next [`STEP`] bytes after those that count. Fails if there's no memory for them.
    #[inline(always)]
    fn room(&mut self) -> Result<&mut [MaybeUninit<u8>; STEP], NoMemory> {
        if self.bytes.capacity() - self.bytes.len() < self.added + STEP {
            let (bytes, grown) = grown(mem::take(&mut self.bytes), self.added);
            self.bytes = bytes;
            grown?;
        }
        let room = self.bytes.spare_capacity_mut().get_mut(self.added..);
        room.and_then(|room| room.first_chunk_mut()).ok_or(NoMemory)
    }
}

impl Receive for Unescaped<'_> {
    #[inline(always)]
    fn push(&mut self, block: &[u8; STEP], length: usize) -> Result<(), NoMemory> {
        *self.room()? = block.map(MaybeUninit::new);
        self.added += length.min(STEP);
        Ok(())
    }

    #[inline(always)]
    fn push_character(&mut self, character: [u8; 4], length: usize) -> Result<(), NoMemory> {
        let [first, second, third, fourth, ..] = self.room()?;
        [*first, *second, *third, *fourth] = character.map(MaybeUninit::new);
        self.added += length.min(character.len());
        Ok(())
    }

    #[expect(unsafe_code, reason = "only the caller knows that the bytes are characters")]
    #[inline(always)]
    unsafe fn finish(mut self) {
        let length = self.bytes.len() + self.added;
        // SAFETY: each byte that counts has been written.
        unsafe { self.bytes.set_len(length) };
        // SAFETY: the bytes were those of a text, and the caller has made sure that the new ones are UTF-8.
        *self.text = unsafe { String::from_utf8_unchecked(self.bytes) };
    }

    #[expect(unsafe_code, reason = "the standard library has no function that takes the word of another check")]
    #[inline(always)]
    fn abandon(self) {
        // SAFETY: the bytes were those of a text, and none has been added to them.
        *self.text = unsafe { String::from_utf8_unchecked(self.bytes) };
    }
}

/// Makes room for more blocks after `bytes` and the `added` ones, and returns the list with all of them. If there's no
/// memory for that, it comes back as it was.
#[expect(unsafe_code, reason = "a list only keeps what is part of it when it grows")]
#[cold]
#[inline(never)]
fn grown(mut bytes: Vec<u8>, added: usize) -> (Vec<u8>, Result<(), NoMemory>) {
    let length = bytes.len();
    // SAFETY: each byte that counts has been written. They stop being part of the list again below.
    unsafe { bytes.set_len(length + added) };
    let grown = memory::reserve_bytes(&mut bytes, 4 * STEP);
    bytes.truncate(length);
    (bytes, grown)
}
