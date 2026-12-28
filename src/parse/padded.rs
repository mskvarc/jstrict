//! A text with zero bytes after it, so that a read may go past its end.

use crate::{
    memory::{self, NoMemory},
    scan::{ascii::CopyAscii, at_best_level},
};
use alloc::string::String;
use simdutf8::basic;

/// The number of zero bytes after a text, which is the length of the longest read of the parser.
pub(super) const PADDING: usize = 64;

/// [`PADDING`] zero bytes as a `str`.
const ZEROS: &str = "\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
const _: () = assert!(ZEROS.len() == PADDING);

/// A text of at most `u32::MAX` bytes with [`PADDING`] zero bytes after it.
///
/// [`new`](Padded::new) writes the zero bytes, and nothing changes the buffer until [`into_text`](Padded::into_text)
/// takes it apart. The memory safety of the parser depends on that.
#[derive(Debug)]
pub(super) struct Padded {
    /// The text and the zero bytes.
    buffer: String,
    /// The length of the text without the zero bytes.
    length: usize,
}

impl Padded {
    /// Copies `text`. Fails if the allocation does.
    pub(super) fn copy(text: &str) -> Result<Padded, NoMemory> {
        Padded::new(memory::copy(text, PADDING)?)
    }

    /// Copies `bytes` if they are UTF-8, and returns `None` if they aren't. Fails if the allocation does.
    #[expect(unsafe_code, reason = "the standard library has no function that checks a text while it copies it")]
    pub(super) fn copy_checked(bytes: &[u8]) -> Result<Option<Padded>, NoMemory> {
        let mut buffer = memory::list(bytes.len().saturating_add(PADDING))?;
        let ascii = at_best_level(CopyAscii {
            from: bytes,
            to: buffer.spare_capacity_mut(),
        });
        // SAFETY: `CopyAscii` has written this many bytes, and there's room for them.
        unsafe { buffer.set_len(ascii) };
        if let Some(rest @ [_, ..]) = bytes.get(ascii..) {
            if basic::from_utf8(rest).is_err() {
                return Ok(None);
            }
            buffer.extend_from_slice(rest);
        }
        buffer.extend_from_slice(ZEROS.as_bytes());
        // SAFETY: the buffer has ASCII, then the rest, which is UTF-8 by itself, and then zero bytes.
        let buffer = unsafe { String::from_utf8_unchecked(buffer) };
        Ok(Some(Padded { buffer, length: bytes.len() }))
    }

    /// Adds the zero bytes to `text`. It only moves if its buffer has too little spare capacity, and then into one that
    /// fits. Fails if that allocation does.
    pub(super) fn new(mut text: String) -> Result<Padded, NoMemory> {
        let length = text.len();
        text.try_reserve_exact(PADDING)?;
        text.push_str(ZEROS);
        Ok(Padded { buffer: text, length })
    }

    /// Returns the text without the zero bytes.
    pub(super) fn text(&self) -> &str {
        self.buffer.get(..self.length).unwrap_or_default()
    }

    /// Lends the parser the text and the zero bytes.
    pub(super) fn lend(&self) -> PaddedText<'_> {
        PaddedText {
            length: self.length,
            bytes: self.buffer.as_bytes(),
        }
    }

    /// Removes the zero bytes and returns the text.
    pub(super) fn into_text(mut self) -> String {
        self.buffer.truncate(self.length);
        self.buffer
    }
}

/// A text and a copy of it that the parser can read, for somebody who moves between two uses of the parser.
///
/// The text and the copy have the same bytes, and nothing changes either of them. The memory safety of the parser depends
/// on that.
#[derive(Debug)]
pub(super) struct CopiedText<'a> {
    /// The text.
    text: &'a str,
    /// The copy.
    copy: Copied,
}

/// The copy of a text, with [`PADDING`] zero bytes after it.
#[derive(Debug)]
enum Copied {
    /// One that needs no allocation, so it's cheap to make.
    Short([u8; LONGEST_SHORT + PADDING]),
    /// One in a buffer of its own.
    Long(Padded),
}

/// The length of the longest text whose copy needs no allocation.
const LONGEST_SHORT: usize = 96;

impl<'a> CopiedText<'a> {
    /// Copies `text`. Fails if there's no memory for it.
    #[inline]
    pub(super) fn new(text: &'a str) -> Result<CopiedText<'a>, NoMemory> {
        let mut bytes = [0; LONGEST_SHORT + PADDING];
        let copy = match PaddedText::copy_to(&mut bytes, text.as_bytes()) {
            Some(_) => Copied::Short(bytes),
            None => Copied::Long(Padded::copy(text)?),
        };
        Ok(CopiedText { text, copy })
    }

    /// Returns the text itself and not the copy.
    #[inline]
    pub(super) fn text(&self) -> &'a str {
        self.text
    }

    /// Lends the parser the copy.
    #[inline]
    pub(super) fn lend(&self) -> PaddedText<'_> {
        PaddedText {
            length: self.text.len(),
            bytes: match &self.copy {
                Copied::Short(bytes) => bytes,
                Copied::Long(padded) => padded.buffer.as_bytes(),
            },
        }
    }
}

impl Default for CopiedText<'_> {
    /// The copy of an empty text.
    fn default() -> Self {
        CopiedText {
            text: "",
            copy: Copied::Short([0; LONGEST_SHORT + PADDING]),
        }
    }
}

/// A text with at least [`PADDING`] zero bytes after it, in a buffer that nothing changes in the meantime.
///
/// Only this file creates one, from a [`Padded`] or a [`CopiedText`], or in a buffer that the caller lends to
/// [`copy_to`](PaddedText::copy_to). The memory safety of the parser depends on that.
#[derive(Clone, Copy, Debug)]
pub(super) struct PaddedText<'t> {
    /// The length of the text without the zero bytes.
    length: usize,
    /// The bytes of the text, and the zero bytes after them.
    bytes: &'t [u8],
}

impl<'t> PaddedText<'t> {
    /// Copies `text` into `room`. Returns `None` if it doesn't fit in there together with the zero bytes.
    #[inline]
    pub(super) fn copy_to(room: &'t mut [u8], text: &[u8]) -> Option<PaddedText<'t>> {
        let (copy, behind) = room.split_at_mut_checked(text.len())?;
        copy.copy_from_slice(text);
        *behind.first_chunk_mut::<PADDING>()? = [0; PADDING];
        Some(PaddedText {
            length: text.len(),
            bytes: room,
        })
    }

    /// Returns the length of the text.
    pub(super) fn len(&self) -> usize {
        self.length
    }

    /// Returns the bytes of the text with the zero bytes after them. Whatever comes after those means nothing.
    pub(super) fn bytes(&self) -> &'t [u8] {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use crate::parse::padded::{PADDING, Padded, PaddedText};
    use alloc::{string::String, vec};

    #[test]
    fn a_text_gets_room_and_comes_back_without_it() {
        let padded = Padded::copy("[\0]").unwrap();
        let lent = padded.lend();
        assert_eq!(lent.len(), 3);
        assert_eq!(lent.bytes().len(), 3 + PADDING);
        assert!(lent.bytes().iter().skip(3).all(|&byte| byte == 0));
        assert_eq!(padded.into_text(), "[\0]");
    }

    #[test]
    fn only_a_text_in_utf_8_is_copied_with_a_check() {
        for (start, end) in [(0, 0), (0, 5), (0, 64), (3, 97), (64, 128)] {
            let (start, end) = ("a".repeat(start), "b".repeat(end));
            for middle in ["", "\u{e9}", "\u{1f600}\u{7ff}"] {
                let text = [&start, middle, &end].concat();
                let copy = Padded::copy_checked(text.as_bytes()).unwrap().unwrap();
                assert_eq!(copy.text(), text);
                assert_eq!(copy.lend().bytes()[text.len()..], [0; PADDING]);
            }
            let wrong = [start.as_bytes(), b"\xff", end.as_bytes()].concat();
            assert!(Padded::copy_checked(&wrong).unwrap().is_none());
        }
    }

    #[test]
    fn a_text_goes_into_a_room_only_with_zero_bytes_behind_it() {
        for spare in 0..3 {
            let mut room = [b'x'; 3 + PADDING + 2];
            let room = &mut room[..3 + PADDING + spare];
            let copy = PaddedText::copy_to(room, b"[1]").unwrap();
            assert_eq!(copy.len(), 3);
            assert_eq!(copy.bytes()[..3], *b"[1]");
            assert_eq!(copy.bytes()[3..3 + PADDING], [0; PADDING]);
        }
        for length in 0..3 + PADDING {
            assert!(PaddedText::copy_to(&mut [0; 3 + PADDING][..length], b"[1]").is_none(), "{length}");
        }
    }

    #[test]
    fn a_buffer_with_enough_room_stays_where_it_is() {
        let mut text = String::with_capacity(2 + PADDING);
        text.push_str("[]");
        let before = text.as_ptr();
        let text = Padded::new(text).unwrap().into_text();
        assert_eq!(text.as_ptr(), before);
    }

    #[test]
    fn a_full_buffer_grows_by_no_more_than_the_room() {
        let text = String::from_utf8(vec![b' '; 10_000]).unwrap();
        assert_eq!(text.capacity(), 10_000);
        assert_eq!(Padded::new(text).unwrap().into_text().capacity(), 10_000 + PADDING);
        assert_eq!(Padded::copy(&" ".repeat(10_000)).unwrap().into_text().capacity(), 10_000 + PADDING);
    }
}
