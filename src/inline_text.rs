//! A text that owns its bytes, and stores a short one inside itself.
//!
//! Most strings, keys and numbers in JSON are short, and allocating each of them would take longer than reading it. A
//! text of up to [`SIZE`] bytes doesn't need an allocation here. That's 24 bytes on a 64-bit target, exactly the length
//! of a UTC time with milliseconds. The bytes of a longer one lie in an allocation of their own, or in the [`Block`] of
//! the tree that it's part of.
//!
//! The last byte says which of the two it is. In UTF-8 every character ends with a byte below 0xC0 (RFC 3629 section
//! 3). So if the byte is below [`LENGTH`], it's the last byte of a text of [`SIZE`] bytes, and from [`LENGTH`] on it's
//! the length of a shorter one. If it's zero, the text is a long one. That's why a text of [`SIZE`] bytes that ends in
//! U+0000 counts as long too.

mod front;
#[cfg(test)]
mod tests;

pub(crate) use crate::inline_text::front::{Text, TextWithFront};

use crate::{
    block::Block,
    memory::{self, NoMemory},
};
use alloc::{boxed::Box, string::String};
use core::{
    cmp::Ordering,
    mem::{self, ManuallyDrop},
    ptr::{self, NonNull},
    slice,
    str,
};

/// The size of a word in bytes.
const WORD: usize = size_of::<usize>();

/// The most bytes that a text stores inside itself, and the size of an [`InlineText`].
pub(crate) const SIZE: usize = 2 * WORD + 8;

/// This is added to the length of a text that's shorter than [`SIZE`]. No text ends with this byte or a larger one.
const LENGTH: u8 = 0xC0;

/// How far the length of a long text is shifted in [`InlineText::tail`], so that the last byte in memory is zero.
const SHIFT: u32 = if cfg!(target_endian = "big") { 8 } else { 0 };

/// A mask that keeps [`SIZE`] bytes, followed by one that clears that many. A window of [`SIZE`] bytes over the two
/// keeps the first few bytes and clears the rest.
static MASKS: [[u8; SIZE]; 2] = [[0xFF; SIZE], [0; SIZE]];

/// A text that owns its bytes. It compares and orders like a `str`.
#[repr(C)]
pub(crate) struct InlineText {
    /// The first bytes of a short text, or the address of a long one.
    text: *mut u8,
    /// The next bytes of a short text, or the block that a long one lies in, or null if it has its own allocation.
    owner: *mut (),
    /// The last bytes of a short text, or the length of a long one. See the module for the last byte in memory.
    tail: u64,
}

const _: () = assert!(size_of::<InlineText>() == SIZE, "a text has bytes beside its fields");

#[expect(unsafe_code, reason = "a text has pointers")]
// SAFETY: nobody changes the bytes of a text, and a block counts its owners atomically.
unsafe impl Send for InlineText {}

#[expect(unsafe_code, reason = "a text has pointers")]
// SAFETY: as for `Send`.
unsafe impl Sync for InlineText {}

impl InlineText {
    /// Copies `text`. Returns `None` if it's too long, or if it has [`SIZE`] bytes and ends in U+0000.
    ///
    /// If it can, it copies [`SIZE`] bytes and clears the ones that don't belong to the text. That takes the same time for
    /// every length, and it needs neither a call to `memcpy` nor a branch on the length.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every text, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn short(text: Text<'_>) -> Option<InlineText> {
        if text.len() > SIZE {
            None
        } else {
            InlineText::of_block(text.front()?, text.len())
        }
    }

    /// Returns the short text of the first `length` bytes of `block`, and clears the others. Returns `None` if the text
    /// has [`SIZE`] bytes and ends in U+0000.
    ///
    /// Those bytes come from whatever is next to the text in its source. If they stayed, a value that's kept or copied
    /// could hold part of a secret that the program has removed.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every text, and a call would spill its registers"
    )]
    #[inline(always)]
    fn of_block(block: [u8; SIZE], length: usize) -> Option<InlineText> {
        let mask = mask(length)?;
        let ((text, owner, tail), (text_mask, owner_mask, tail_mask)) = (words(&block)?, words(mask)?);
        // The last byte is zero if the text is shorter, and then it takes the length.
        let marker = if length < SIZE { u64::from(LENGTH) | length as u64 } else { 0 };
        let tail = tail & tail_mask | u64::from_be(marker);
        if last_byte(tail) == 0 {
            return None;
        }
        Some(InlineText {
            text: ptr::without_provenance_mut(text & text_mask),
            owner: ptr::without_provenance_mut(owner & owner_mask),
            tail,
        })
    }

    /// Returns the long text at `text`.
    ///
    /// # Safety
    ///
    /// The text has `length` bytes of UTF-8 there and doesn't fit into a short one. They lie in `block`, or in an
    /// allocation of exactly their size. They stay there until the result is dropped, or for good if it never is.
    #[expect(unsafe_code, reason = "a text can lie in a block")]
    #[inline]
    pub(crate) unsafe fn long(text: NonNull<u8>, length: usize, block: Option<Block>) -> InlineText {
        InlineText {
            text: text.as_ptr(),
            owner: block.map_or(ptr::null_mut(), Block::as_ptr),
            tail: (length as u64) << SHIFT,
        }
    }

    /// Takes over a text that isn't short.
    #[expect(unsafe_code, reason = "a `Box` is taken apart")]
    fn boxed(text: Box<str>) -> InlineText {
        let length = text.len();
        let text = NonNull::from(Box::leak(text)).cast();
        // SAFETY: that was a `str` in an allocation of its size, and the callers have tried whether it's short.
        unsafe { InlineText::long(text, length, None) }
    }

    /// Whether this is a long text.
    #[inline]
    fn is_long(&self) -> bool {
        last_byte(self.tail) == 0
    }

    /// Whether this is a short text, which owns nothing.
    #[inline]
    pub(crate) fn is_short(&self) -> bool {
        !self.is_long()
    }

    /// Returns the block that the text lies in, if it does.
    #[expect(unsafe_code, reason = "the text stores the address of its block")]
    #[inline]
    pub(crate) fn block(&self) -> Option<Block> {
        let owner = if self.is_long() { self.owner } else { ptr::null_mut() };
        // SAFETY: a long text has the address of a block here, or null. It's an owner of the block, or lies in it.
        unsafe { Block::from_ptr(owner) }
    }

    /// Returns how many owners of its block this is once the list it's in has thawed.
    #[inline]
    pub(crate) fn owners(&self) -> usize {
        usize::from(self.is_long() && !self.owner.is_null())
    }

    /// Whether an owner of this text should rather get a copy than keep the whole block alive.
    #[inline]
    pub(crate) fn is_small(&self) -> bool {
        self.block().is_some_and(|block| block.is_large_for(self.as_str().len()))
    }

    /// Makes a copy with an allocation of its own of a long text that lies in a block and isn't an owner of it. An owner
    /// would stay one, and the block would never be freed.
    pub(crate) fn leave_block(&mut self) -> Result<(), NoMemory> {
        if self.block().is_some() {
            let own = InlineText::boxed(memory::boxed(self.as_str())?);
            mem::forget(mem::replace(self, own));
        }
        Ok(())
    }

    /// Returns the length of a long text.
    #[inline]
    fn long_length(&self) -> usize {
        // It was a `usize`, so it always fits into one.
        usize::try_from(self.tail >> SHIFT).unwrap_or_default()
    }

    /// Returns the length of a short text.
    #[inline]
    fn short_length(&self) -> usize {
        usize::from(last_byte(self.tail).wrapping_sub(LENGTH)).min(SIZE)
    }

    /// Returns a short text as a block, or `None` if this is a long one.
    #[expect(unsafe_code, reason = "a short text goes over all fields")]
    #[inline]
    pub(crate) fn front(&self) -> Option<Front<'_>> {
        if self.is_long() {
            return None;
        }
        let length = self.short_length();
        // SAFETY: the assertion above says that the fields have `SIZE` bytes and no others between them, so all of them have
        // been written. An array of bytes has the alignment 1.
        let bytes = unsafe { &*ptr::from_ref(self).cast::<[u8; SIZE]>() };
        Some(Front {
            bytes,
            mask: mask(length)?,
            length,
        })
    }

    /// Returns the text as a `str`.
    #[expect(unsafe_code, reason = "the text is behind a pointer or goes over all fields")]
    #[inline]
    pub(crate) fn as_str(&self) -> &str {
        let (text, length) = if self.is_long() {
            (self.text.cast_const(), self.long_length())
        } else {
            (ptr::from_ref(self).cast(), self.short_length())
        };
        // SAFETY: a short text has at most `SIZE` bytes, and the assertion above says that the fields have no others beside
        // them. For a long one, `long` asks for that many bytes that stay for as long as the text.
        let bytes = unsafe { slice::from_raw_parts(text, length) };
        // SAFETY: `short` puts a whole `str` in front of a short text and stores its length so that the lines above
        // give it back: `LENGTH` and the length, or a last byte of UTF-8, which is below `LENGTH`. `long` asks for UTF-8.
        // Nothing else writes the fields.
        unsafe { str::from_utf8_unchecked(bytes) }
    }

    /// Returns a copy of a short text, or `None` if this is a long one.
    #[inline]
    pub(crate) fn copy_of_short(&self) -> Option<InlineText> {
        (!self.is_long()).then(|| InlineText { ..*self })
    }

    /// Whether the two are stored alike. Then they're the same text. If not, two short ones differ.
    #[inline]
    pub(crate) fn has_same_words(&self, other: &InlineText) -> bool {
        (self.text.addr() ^ other.text.addr()) | (self.owner.addr() ^ other.owner.addr()) == 0 && self.tail == other.tail
    }

    /// Returns the buffer of a long text that has one of its own.
    #[inline]
    fn buffer(&self) -> *mut str {
        ptr::slice_from_raw_parts_mut(self.text, self.long_length()) as *mut str
    }

    /// Gives back what a long text owns.
    #[expect(unsafe_code, reason = "the text is behind a pointer")]
    #[inline(never)]
    fn free(&mut self) {
        match self.block() {
            // SAFETY: the text was an owner. One that lies in its block isn't dropped.
            Some(block) => unsafe { block.remove_owner() },
            // SAFETY: `boxed` took this apart.
            None => drop(unsafe { Box::from_raw(self.buffer()) }),
        }
    }
}

/// Returns a mask that keeps the first `length` of [`SIZE`] bytes, or `None` if that's more than there are.
#[inline]
fn mask(length: usize) -> Option<&'static [u8; SIZE]> {
    MASKS.as_flattened().get(SIZE.checked_sub(length)?..)?.first_chunk()
}

/// A short text with everything that is stored with it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Front<'t> {
    /// The text, and bytes that mean nothing after it.
    pub(crate) bytes: &'t [u8; SIZE],
    /// A mask that keeps the bytes of the text.
    pub(crate) mask: &'static [u8; SIZE],
    /// The length of the text.
    pub(crate) length: usize,
}

/// Returns the last byte in memory of the last word.
#[inline]
fn last_byte(tail: u64) -> u8 {
    let [.., last] = tail.to_ne_bytes();
    last
}

/// Returns the bytes of a text by the fields of an [`InlineText`].
#[inline]
fn words(block: &[u8; SIZE]) -> Option<(usize, usize, u64)> {
    let (text, rest) = block.split_first_chunk()?;
    let (owner, rest) = rest.split_first_chunk()?;
    Some((
        usize::from_ne_bytes(*text),
        usize::from_ne_bytes(*owner),
        u64::from_ne_bytes(*rest.first_chunk()?),
    ))
}

impl Drop for InlineText {
    #[inline]
    fn drop(&mut self) {
        if self.is_long() {
            self.free();
        }
    }
}

/// Copies a short text. A long one that lies in a block is shared, unless it's small against the block.
impl Clone for InlineText {
    #[inline]
    fn clone(&self) -> InlineText {
        if let Some(short) = self.copy_of_short() {
            return short;
        }
        match self.block() {
            Some(block) if !self.is_small() => {
                block.add_owners(1);
                InlineText { ..*self }
            }
            Some(_) | None => InlineText::boxed(self.as_str().into()),
        }
    }
}

impl Default for InlineText {
    fn default() -> InlineText {
        InlineText::from("")
    }
}

impl PartialEq for InlineText {
    /// A text that fits is always short, and the bytes after a short text are zeros. So two short texts are the same if
    /// all their bytes are, and a short one never has the bytes of a long one.
    #[inline]
    fn eq(&self, other: &InlineText) -> bool {
        self.has_same_words(other) || self.is_long() && other.is_long() && self.as_str() == other.as_str()
    }
}

impl Eq for InlineText {}

impl PartialOrd for InlineText {
    fn partial_cmp(&self, other: &InlineText) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for InlineText {
    fn cmp(&self, other: &InlineText) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl From<&str> for InlineText {
    #[inline]
    fn from(text: &str) -> InlineText {
        InlineText::short(Text::Alone(text)).unwrap_or_else(|| InlineText::boxed(text.into()))
    }
}

/// Copies a short text and frees its buffer. Any other text keeps its buffer.
impl From<String> for InlineText {
    fn from(text: String) -> InlineText {
        InlineText::short(Text::Alone(&text)).unwrap_or_else(|| InlineText::boxed(text.into_boxed_str()))
    }
}

/// Copies a short text and frees its buffer. Any other text keeps its buffer.
impl From<Box<str>> for InlineText {
    fn from(text: Box<str>) -> InlineText {
        InlineText::short(Text::Alone(&text)).unwrap_or_else(|| InlineText::boxed(text))
    }
}

/// Copies a short text, or one that lies in a block, into a new buffer. Any other text hands over its own.
impl From<InlineText> for String {
    #[expect(unsafe_code, reason = "a `Box` is put together again")]
    fn from(text: InlineText) -> String {
        if !text.is_long() || text.block().is_some() {
            return String::from(text.as_str());
        }
        let text = ManuallyDrop::new(text);
        // SAFETY: `boxed` took this apart, and `text` isn't dropped.
        unsafe { Box::from_raw(text.buffer()) }.into_string()
    }
}
