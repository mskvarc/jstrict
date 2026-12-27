//! A text that owns its bytes, and stores a short one inside itself.
//!
//! Most strings, keys and numbers in JSON are short, and allocating each of them would take longer than reading it. A
//! text of up to [`SIZE`] bytes doesn't need an allocation here. That's 24 bytes on a 64-bit target, exactly the length
//! of a UTC time with milliseconds. A longer text is a `Box<str>`.
//!
//! The last byte of a short text has two uses. In UTF-8 every character ends with a byte below 0xC0 (RFC 3629 section
//! 3). So if the byte is below [`LENGTH`], it's the last byte of a text of [`SIZE`] bytes, and from [`LENGTH`] on it's
//! the length of a shorter one. It's never zero, which leaves the compiler a value that marks a `Box<str>`. That's why
//! a text of [`SIZE`] bytes that ends in U+0000 is a `Box<str>` too.

#[cfg(test)]
mod tests;

use crate::memory::{self, NoMemory};
use alloc::{boxed::Box, string::String};
use core::{cmp::Ordering, num::NonZero, ops::Range, ptr, str};

/// The size of a word in bytes.
const WORD: usize = size_of::<usize>();

/// The most bytes that a text stores inside itself, and the size of an [`InlineText`]: three words, the same as a
/// `Vec`.
const SIZE: usize = 3 * WORD;

/// This is added to the length of a text that's shorter than [`SIZE`]. No text ends with this byte or a larger one.
const LENGTH: u8 = 0xC0;

/// A mask that keeps [`SIZE`] bytes, followed by one that clears that many. A window of [`SIZE`] bytes over the two
/// keeps the first few bytes and clears the rest.
static MASKS: [[u8; SIZE]; 2] = [[0xFF; SIZE], [0; SIZE]];

/// A text that owns its bytes. It compares and orders like a `str`.
#[derive(Clone)]
pub(crate) enum InlineText {
    /// A short text.
    Inline(ShortText),
    /// Any other text.
    Boxed(Box<str>),
}

impl InlineText {
    /// Copies the part of `source` at `range`, which starts and ends between two characters. Fails if it doesn't fit
    /// into a short text and there's no memory for it.
    #[inline]
    pub(crate) fn part_of(source: &str, range: Range<usize>) -> Result<InlineText, NoMemory> {
        debug_assert!(source.get(range.clone()).is_some(), "{range:?} does not lie between characters of the source");
        Ok(match ShortText::part_of(source, range.clone()) {
            Some(short) => InlineText::Inline(short),
            None => InlineText::Boxed(memory::boxed(source.get(range).ok_or(NoMemory)?)?),
        })
    }

    /// Returns the text as a `str`.
    #[inline]
    pub(crate) fn as_str(&self) -> &str {
        match self {
            InlineText::Inline(short) => short.as_str(),
            InlineText::Boxed(text) => text,
        }
    }
}

/// The bytes of a short text, [`ShortText::len`] of them, with zeros after them.
///
/// Only [`ShortText::part_of`] creates one, and nothing changes it afterwards.
#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct ShortText {
    /// All bytes except the last one.
    bytes: [u8; SIZE - 1],
    /// The last byte of a text of [`SIZE`] bytes, or [`LENGTH`] plus the length of a shorter one.
    last: NonZero<u8>,
}

impl ShortText {
    /// Copies the part of `source` at `range`. Returns `None` if it's too long, or if it has [`SIZE`] bytes and ends in
    /// U+0000.
    ///
    /// If it can, it copies [`SIZE`] bytes out of `source` and clears the ones that don't belong to the text. That
    /// takes the same time for every length, and it needs neither a call to `memcpy` nor a branch on the length.
    #[inline]
    fn part_of(source: &str, range: Range<usize>) -> Option<ShortText> {
        let text = source.get(range.clone())?.as_bytes();
        if text.len() > SIZE {
            return None;
        }
        let [bytes @ .., last] = match source.as_bytes().get(range.start..).and_then(<[u8]>::first_chunk) {
            Some(front) => cleared(*front, text.len())?,
            None => padded(text)?,
        };
        let last = match u8::try_from(text.len()) {
            Ok(length) if text.len() < SIZE => LENGTH + length,
            Ok(_) | Err(_) => last,
        };
        Some(ShortText {
            bytes,
            last: NonZero::new(last)?,
        })
    }

    /// Returns the length of the text, which is never more than [`SIZE`]. If the last byte belongs to the text itself,
    /// the difference is larger than that, and the minimum is [`SIZE`].
    #[inline]
    fn len(&self) -> usize {
        usize::from(self.last.get().wrapping_sub(LENGTH)).min(SIZE)
    }

    /// Returns all bytes, with the last one as it's stored.
    #[expect(unsafe_code, reason = "the text goes over both fields")]
    #[inline]
    fn whole(&self) -> &[u8; SIZE] {
        const { assert!(size_of::<ShortText>() == SIZE, "a short text has bytes beside its fields") };
        let whole: *const [u8; SIZE] = ptr::from_ref(self).cast();
        // SAFETY: the fields of a `ShortText` are `SIZE` bytes, because core gives `NonZero<u8>` the layout of `u8`. The assertion
        // says that there are no others, so all bytes are written, and `repr(C)` keeps them in order. An array of bytes has
        // the alignment 1. The pointer comes from a reference to all of `self`, which the result borrows.
        unsafe { &*whole }
    }

    /// Returns the text as a `str`.
    #[inline]
    fn as_str(&self) -> &str {
        let (text, _) = self.whole().split_at(self.len());
        #[expect(unsafe_code, reason = "a check takes longer than most of what is done with the text")]
        // SAFETY: `ShortText::part_of` made this value. It put a whole `str` in front, and stored its length so that `ShortText::len`
        // gives it back: `LENGTH` and the length, or a last byte of UTF-8, which is below `LENGTH`. The fields are private to
        // this file, and nothing in it writes them. So `text` holds the bytes of that `str`.
        let text = unsafe { str::from_utf8_unchecked(text) };
        text
    }
}

/// Replaces everything after the first `length` bytes of `front` with zeros. Returns `None` if `front` has fewer bytes
/// than that.
///
/// Those bytes come from whatever is next to the text in its source. If they stayed, a value that's kept or copied
/// could hold part of a secret that the program has removed. This works word by word and compares nothing with
/// `length`, so there's no branch.
#[inline]
fn cleared(mut front: [u8; SIZE], length: usize) -> Option<[u8; SIZE]> {
    let mask: &[u8; SIZE] = MASKS.as_flattened().get(SIZE.checked_sub(length)?..)?.first_chunk()?;
    let ((words, _), (masks, _)) = (front.as_chunks_mut::<WORD>(), mask.as_chunks::<WORD>());
    for (word, mask) in words.iter_mut().zip(masks) {
        *word = (usize::from_ne_bytes(*word) & usize::from_ne_bytes(*mask)).to_ne_bytes();
    }
    Some(front)
}

/// Returns `text` with zeros after it, or `None` if it's longer than [`SIZE`].
///
/// If this were inlined, its call to `memcpy` would slow down the loop of the parser, although few texts of a document
/// get here.
#[inline(never)]
fn padded(text: &[u8]) -> Option<[u8; SIZE]> {
    let mut block = [0; SIZE];
    block.get_mut(..text.len())?.copy_from_slice(text);
    Some(block)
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
        match (self, other) {
            (InlineText::Inline(left), InlineText::Inline(right)) => left.whole() == right.whole(),
            (InlineText::Boxed(left), InlineText::Boxed(right)) => left == right,
            (InlineText::Inline(_), InlineText::Boxed(_)) | (InlineText::Boxed(_), InlineText::Inline(_)) => false,
        }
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
        match ShortText::part_of(text, 0..text.len()) {
            Some(short) => InlineText::Inline(short),
            None => InlineText::Boxed(text.into()),
        }
    }
}

/// Copies a short text and frees its buffer. Any other text keeps its buffer.
impl From<String> for InlineText {
    fn from(text: String) -> InlineText {
        match ShortText::part_of(&text, 0..text.len()) {
            Some(short) => InlineText::Inline(short),
            None => InlineText::Boxed(text.into_boxed_str()),
        }
    }
}

/// Copies a short text and frees its buffer. Any other text keeps its buffer.
impl From<Box<str>> for InlineText {
    fn from(text: Box<str>) -> InlineText {
        match ShortText::part_of(&text, 0..text.len()) {
            Some(short) => InlineText::Inline(short),
            None => InlineText::Boxed(text),
        }
    }
}

/// Copies a short text into a new buffer. Any other text hands over its own.
impl From<InlineText> for String {
    fn from(text: InlineText) -> String {
        match text {
            InlineText::Inline(short) => String::from(short.as_str()),
            InlineText::Boxed(text) => text.into_string(),
        }
    }
}
