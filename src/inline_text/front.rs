//! A text that is about to be copied, with what is known about the bytes behind it.

use crate::inline_text::SIZE;
use core::{marker::PhantomData, ops::Range, ptr::NonNull, slice, str};

/// A text of which the first [`SIZE`] bytes can be read, even if it's shorter.
///
/// It's part of a longer text, or has zeros after it. Copying a whole block takes the same time for every length, and
/// with this there's no need to ask whether that many bytes are there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextWithFront<'t> {
    /// The first byte.
    start: NonNull<u8>,
    /// The length of the text in bytes.
    length: usize,
    /// Borrows the text.
    text: PhantomData<&'t str>,
}

impl<'t> TextWithFront<'t> {
    /// Returns the text of `length` bytes at `start`.
    ///
    /// # Safety
    ///
    /// There are `length` bytes of UTF-8 at `start`, and at least [`SIZE`] bytes that have been written. Nobody writes to
    /// them during `'t`.
    #[expect(unsafe_code, reason = "a slice can't say that there are readable bytes behind it")]
    #[inline]
    pub(crate) const unsafe fn new(start: NonNull<u8>, length: usize) -> TextWithFront<'t> {
        TextWithFront {
            start,
            length,
            text: PhantomData,
        }
    }

    /// Returns the length of the text in bytes.
    #[inline]
    fn len(self) -> usize {
        self.length
    }

    /// Returns the first bytes of the text and whatever comes after it.
    #[expect(unsafe_code, reason = "the bytes behind the text aren't part of a slice")]
    #[inline]
    fn front(self) -> &'t [u8; SIZE] {
        // SAFETY: `new` asks for that many bytes. An array of bytes has the alignment 1.
        unsafe { self.start.cast().as_ref() }
    }

    /// Returns the text as a `str`.
    #[expect(unsafe_code, reason = "the text is behind a pointer")]
    #[inline]
    fn as_str(self) -> &'t str {
        // SAFETY: `new` asks for that many bytes.
        let bytes = unsafe { slice::from_raw_parts(self.start.as_ptr(), self.length) };
        // SAFETY: `new` asks for UTF-8.
        unsafe { str::from_utf8_unchecked(bytes) }
    }
}

/// A text that is about to be copied.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Text<'t> {
    /// One that can be read a block at a time.
    WithFront(TextWithFront<'t>),
    /// Any other one.
    Alone(&'t str),
}

impl<'t> Text<'t> {
    /// Returns the part of `source` at `range`, or `None` if it isn't one that starts and ends between two characters.
    #[expect(unsafe_code, reason = "a slice can't say that there are readable bytes behind it")]
    #[inline]
    pub(crate) fn part_of(source: &'t str, range: Range<usize>) -> Option<Text<'t>> {
        let text = source.get(range.clone())?;
        let Some(front) = source.as_bytes().get(range.start..).filter(|front| front.len() >= SIZE) else {
            return Some(Text::Alone(text));
        };
        // SAFETY: `front` has at least `SIZE` bytes, and starts with all bytes of `text`. `'t` borrows both.
        Some(Text::WithFront(unsafe { TextWithFront::new(NonNull::from(front).cast(), text.len()) }))
    }

    /// Returns the length of the text in bytes.
    #[inline]
    pub(super) fn len(self) -> usize {
        match self {
            Text::WithFront(text) => text.len(),
            Text::Alone(text) => text.len(),
        }
    }

    /// Returns the first [`SIZE`] bytes. What comes after the text means nothing. Returns `None` if the text is longer
    /// and nothing is known about it.
    #[inline]
    pub(super) fn front(self) -> Option<[u8; SIZE]> {
        match self {
            Text::WithFront(text) => Some(*text.front()),
            Text::Alone(text) => padded(text.as_bytes()),
        }
    }

    /// Returns the text as a `str`.
    #[inline]
    pub(crate) fn as_str(self) -> &'t str {
        match self {
            Text::WithFront(text) => text.as_str(),
            Text::Alone(text) => text,
        }
    }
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
