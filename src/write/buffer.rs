//! Collects the written text on its way to the output.
//!
//! Every method takes the [`Buffer`] and returns it with more text in it, and nobody else can have it in the meantime.
//! It's two words, the room and the end of the text in it, so the compiler can keep both in registers. If the end were
//! in memory, each step would have to wait for the one before it.
//!
//! The output is passed along as an argument, for a method that finds no room. The text then goes out and the room is
//! empty again.

#[cfg(test)]
mod tests;

use crate::{
    inline_text::{InlineText, SIZE},
    scan::has_stop_within,
    write::{
        escape::plain,
        escaped_copy::{Copied, copy_escaped, write_escaped, write_short_escaped},
        text_copy::{MEDIUM, SHORT, copy, copy_long, copy_medium, write_plain, write_short},
    },
};
use core::{fmt, ops::Range, str};

/// The size of a buffer in bytes. All of it is set to zero first, so a larger one would mean more work for short texts.
pub(super) const ROOM: usize = 2048;

/// How many bytes [`Buffer::with_room`] makes room for: a comma, the start of a line, a short key, a colon and a
/// number.
const TOKENS: usize = 64;

/// How many bytes are copied at once if that many can be read, even if fewer are wanted.
const BLOCK: usize = 32;

/// Text that's being collected for an output.
pub(super) struct Buffer<'r> {
    /// The text, followed by bytes that mean nothing.
    room: &'r mut [u8; ROOM],
    /// Where the text ends. That's always after a whole character.
    end: usize,
}

impl<'r> Buffer<'r> {
    /// Creates an empty buffer, whatever is in `room`.
    #[inline]
    pub(super) fn new(room: &'r mut [u8; ROOM]) -> Buffer<'r> {
        Buffer { room, end: 0 }
    }

    /// Hands the remaining text to the output.
    pub(super) fn finish(self, out: &mut dyn fmt::Write) -> fmt::Result {
        self.hand_over(out).map(|_| ())
    }

    /// Makes sure that there's room for [`TOKENS`] bytes. This lets the compiler leave out most of the checks on what's
    /// added next.
    #[inline]
    pub(super) fn with_room(self, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        if self.end > ROOM - TOKENS { self.hand_over(out) } else { Ok(self) }
    }

    /// Adds `characters`, which have to be ASCII. The mask doesn't change an ASCII character, and it guarantees that
    /// the result is ASCII whatever a caller passes.
    #[inline]
    pub(super) fn ascii<const N: usize>(mut self, out: &mut dyn fmt::Write, characters: [u8; N]) -> Result<Buffer<'r>, fmt::Error> {
        debug_assert!(characters.is_ascii(), "{characters:?} is more than ASCII");
        let characters = characters.map(|character| character & 0x7f);
        match self.block() {
            Some(room) => {
                *room = characters;
                self.end += N;
                Ok(self)
            }
            None => self.ascii_with_more_room(out, &characters),
        }
    }

    /// Adds `text` as it is.
    #[inline]
    pub(super) fn text(mut self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        let behind = self.end + text.len();
        match self.room.get_mut(self.end..behind) {
            Some(room) => {
                copy(room, text.as_bytes());
                self.end = behind;
                Ok(self)
            }
            None => self.text_with_more_room(out, text),
        }
    }

    /// Adds the part of `source` at `range` as it is.
    ///
    /// For any length up to [`BLOCK`] it copies that many bytes, so the work doesn't depend on the length. What's added
    /// next overwrites the excess.
    pub(super) fn part(mut self, out: &mut dyn fmt::Write, source: &str, range: Range<usize>) -> Result<Buffer<'r>, fmt::Error> {
        let part = source.get(range.clone()).ok_or(fmt::Error)?;
        if part.len() <= BLOCK
            && let Some(block) = source.as_bytes().get(range.start..).and_then(<[u8]>::first_chunk::<BLOCK>)
            && let Some(room) = self.block()
        {
            *room = *block;
            self.end += part.len();
            return Ok(self);
        }
        self.text(out, part)
    }

    /// Adds a text that is stored in a value, as it is.
    ///
    /// A short one is copied as a whole block, whatever its length is. What's added next overwrites the excess.
    #[inline]
    pub(super) fn stored_text(mut self, out: &mut dyn fmt::Write, text: &InlineText) -> Result<Buffer<'r>, fmt::Error> {
        if let Some(front) = text.front()
            && let Some(room) = self.block()
        {
            *room = *front.bytes;
            self.end += front.length;
            return Ok(self);
        }
        self.text(out, text.as_str())
    }

    /// Adds a text that is stored in a value as a JSON string, as [`Buffer::string`] does. A short one without an escape
    /// takes the same steps for every length.
    #[inline]
    pub(super) fn stored_string(mut self, out: &mut dyn fmt::Write, text: &InlineText) -> Result<Buffer<'r>, fmt::Error> {
        if let Some(front) = text.front()
            && let Some([open, room @ ..]) = self.block::<{ SIZE + 2 }>()
            && !has_stop_within(front.bytes, front.mask)
        {
            *open = b'"';
            *room.first_chunk_mut().ok_or(fmt::Error)? = *front.bytes;
            *room.get_mut(front.length).ok_or(fmt::Error)? = b'"';
            self.end += front.length + 2;
            return Ok(self);
        }
        self.string_of_any_length(out, text.as_str())
    }

    /// Adds `before`, which has to be ASCII, a key that is stored in a value, and a colon.
    #[inline]
    pub(super) fn stored_key(mut self, out: &mut dyn fmt::Write, before: u8, key: &InlineText) -> Result<Buffer<'r>, fmt::Error> {
        debug_assert!(before.is_ascii(), "{before} is more than ASCII");
        if let Some(front) = key.front()
            && let Some([first, open, room @ ..]) = self.block::<{ SIZE + 4 }>()
            && !has_stop_within(front.bytes, front.mask)
        {
            (*first, *open) = (before & 0x7f, b'"');
            *room.first_chunk_mut().ok_or(fmt::Error)? = *front.bytes;
            *room.get_mut(front.length..).and_then(<[u8]>::first_chunk_mut).ok_or(fmt::Error)? = *b"\":";
            self.end += front.length + 4;
            return Ok(self);
        }
        self.ascii(out, [before])?.string_of_any_length(out, key.as_str())?.ascii(out, *b":")
    }

    /// Adds `text` as a JSON string, with its quotation marks and escapes.
    #[inline]
    pub(super) fn string(mut self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        if let Some(room) = self.block()
            && write_short(room, text.as_bytes())
        {
            self.end += text.len() + 2;
            return Ok(self);
        }
        self.string_of_any_length(out, text)
    }

    /// Does the same as [`Buffer::string`], for a string of any length. Kept out of line because most strings are
    /// short.
    ///
    /// It only contains the code that a string of up to [`MEDIUM`] bytes needs. Every other case is a call that comes
    /// last in the function that makes it, so a string of that length needs no memory on the stack.
    #[inline(never)]
    fn string_of_any_length(mut self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        if (SHORT + 1..=MEDIUM).contains(&text.len()) {
            match self.plain_string(text, copy_medium) {
                Ok(()) => Ok(self),
                Err(copied) => self.string_with_escapes(out, text, copied),
            }
        } else if text.len() > MEDIUM {
            self.long_string(out, text)
        } else {
            self.short_string_with_escapes(out, text)
        }
    }

    /// Does the same as [`Buffer::string`], for a string of more than [`MEDIUM`] bytes.
    #[inline(never)]
    fn long_string(mut self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        match self.plain_string(text, copy_long) {
            Ok(()) => Ok(self),
            Err(copied) => self.string_with_escapes(out, text, copied),
        }
    }

    /// Does the same as [`Buffer::string`], for a string of up to [`SHORT`] bytes that needs an escape or didn't find
    /// room.
    #[inline(never)]
    fn short_string_with_escapes(mut self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        if let Some(room) = self.block()
            && let Some(length) = write_short_escaped(room, text.as_bytes())
        {
            self.end += length;
            return Ok(self);
        }
        self.string_with_escapes(out, text, 0)
    }

    /// Adds `text` with quotation marks if there's room for it and none of its bytes needs an escape. An `Err` is the
    /// one of [`write_plain`].
    #[inline]
    fn plain_string(&mut self, text: &str, copy: impl FnOnce(&mut [u8], &[u8]) -> Result<(), usize>) -> Result<(), usize> {
        let behind = self.end + text.len() + 2;
        write_plain(self.room.get_mut(self.end..behind).unwrap_or_default(), text.as_bytes(), copy)?;
        self.end = behind;
        Ok(())
    }

    /// Adds the character `with` `count` times. It has to be ASCII, as for [`Buffer::ascii`].
    #[inline]
    pub(super) fn fill(mut self, out: &mut dyn fmt::Write, with: u8, count: usize) -> Result<Buffer<'r>, fmt::Error> {
        debug_assert!(with.is_ascii(), "{with} is more than ASCII");
        let with = with & 0x7f;
        if count <= BLOCK
            && let Some(room) = self.block::<BLOCK>()
        {
            *room = [with; BLOCK];
            self.end += count;
            return Ok(self);
        }
        self.fill_in_pieces(out, with, count)
    }

    /// Returns the `N` bytes after the text, if there's room for that many.
    #[inline]
    fn block<const N: usize>(&mut self) -> Option<&mut [u8; N]> {
        self.room.get_mut(self.end..)?.first_chunk_mut()
    }

    /// Does the same as [`Buffer::string`], for a string that has an escape or didn't find room. Its first `copied`
    /// bytes are already there, after the position of the opening quotation mark. If there's no room for that mark,
    /// `copied` is 0.
    #[inline(never)]
    fn string_with_escapes(mut self, out: &mut dyn fmt::Write, text: &str, copied: usize) -> Result<Buffer<'r>, fmt::Error> {
        if self.end == ROOM {
            self = self.hand_over(out)?;
        }
        match write_escaped(self.room.get_mut(self.end..).ok_or(fmt::Error)?, text, copied) {
            Ok(length) => {
                self.end += length;
                Ok(self)
            }
            Err(Copied { read, written }) => {
                self.end += written;
                self.rest_of_a_string(out, text.get(read..).ok_or(fmt::Error)?)
            }
        }
    }

    /// Adds `text` with its escapes and the closing quotation mark, when the room is too short for it.
    #[cold]
    #[inline(never)]
    fn rest_of_a_string(self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        let (mut buffer, mut rest) = (self, text);
        while !rest.is_empty() {
            // A part that has no escape and is longer than the room goes to the output as it is.
            if rest.len() > ROOM
                && let Some((plain, behind)) = rest.split_at_checked(plain(rest.as_bytes()))
                && plain.len() > ROOM
            {
                buffer = buffer.text(out, plain)?;
                rest = behind;
                continue;
            }
            buffer = buffer.hand_over(out)?;
            let Copied { read, written } = copy_escaped(buffer.room, rest, 0);
            buffer.end = written;
            rest = rest.get(read..).ok_or(fmt::Error)?;
        }
        buffer.ascii(out, *b"\"")
    }

    /// Does the same as [`Buffer::fill`], for any count.
    #[cold]
    #[inline(never)]
    fn fill_in_pieces(mut self, out: &mut dyn fmt::Write, with: u8, mut count: usize) -> Result<Buffer<'r>, fmt::Error> {
        while count > 0 {
            if self.end == ROOM {
                self = self.hand_over(out)?;
            }
            let room = self.room.get_mut(self.end..).ok_or(fmt::Error)?;
            let piece = count.min(room.len());
            room.iter_mut().take(piece).for_each(|byte| *byte = with);
            self.end += piece;
            count -= piece;
        }
        Ok(self)
    }

    /// Does the same as [`Buffer::ascii`], when there's no room.
    #[cold]
    #[inline(never)]
    fn ascii_with_more_room(self, out: &mut dyn fmt::Write, characters: &[u8]) -> Result<Buffer<'r>, fmt::Error> {
        self.text_with_more_room(out, str::from_utf8(characters).map_err(|_| fmt::Error)?)
    }

    /// Does the same as [`Buffer::text`], when there's no room for the text.
    #[cold]
    #[inline(never)]
    fn text_with_more_room(self, out: &mut dyn fmt::Write, text: &str) -> Result<Buffer<'r>, fmt::Error> {
        let mut empty = self.hand_over(out)?;
        match empty.room.get_mut(..text.len()) {
            Some(room) => {
                room.copy_from_slice(text.as_bytes());
                empty.end = text.len();
            }
            None => out.write_str(text)?,
        }
        Ok(empty)
    }

    /// Hands the text to the output, and returns an empty buffer.
    #[expect(unsafe_code, reason = "the methods of this file only add whole characters, so the text needs no other check")]
    #[cold]
    #[inline(never)]
    fn hand_over(self, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        let text = self.room.get(..self.end).ok_or(fmt::Error)?;
        debug_assert!(str::from_utf8(text).is_ok(), "{text:?} is no text");
        // SAFETY: a buffer starts empty, and only the methods in this file write to its room and move its end. Each of
        // them only moves the end past bytes that it has written there: whole texts, parts of a text that end with a
        // whole character, and ASCII. This holds whatever a kernel of `scan` answers, as `escaped_copy` explains.
        out.write_str(unsafe { str::from_utf8_unchecked(text) })?;
        Ok(Buffer::new(self.room))
    }
}
