//! Writes strings into the room.
//!
//! Most strings are short and need no escape. So [`Room::string`] and [`Room::key`] are compiled into the code of each
//! type and write such a string right there. Any other string takes a call. The first function out of line only does
//! what a string of up to [`MEDIUM`] bytes needs, and each of the others is the last thing that its caller does.

use crate::{
    scan::stop,
    serde::text::room::{Comma, Room},
    write::{
        escaped_copy::{BLOCK, Copied, copy_escaped, write_escaped, write_short_escaped},
        text_copy::{MEDIUM, SHORT, copy_long, copy_medium, copy_plain, write_plain, write_short},
    },
};

impl Room<'_> {
    /// Adds `text` as a JSON string, with its quotation marks and escapes.
    #[inline]
    pub(in crate::serde::text) fn string(&mut self, text: &str) {
        if let Some(room) = self.block::<{ SHORT + 2 }>()
            && write_short(room, text.as_bytes())
        {
            self.end += text.len() + 2;
        } else {
            self.string_of_any_length(text);
        }
    }

    /// Adds the comma before a member, `key` as a JSON string, and a colon.
    ///
    /// Every time the end moves, that has to wait for the move before it. So for most keys it only moves once.
    #[inline]
    pub(in crate::serde::text) fn key(&mut self, comma: Comma, key: &str) {
        let start = match comma {
            Comma::Absent => 0,
            Comma::Present => 1,
        };
        if let Some(room) = self.block::<{ SHORT + 4 }>()
            && let Some(string) = room.get_mut(start..).and_then(<[u8]>::first_chunk_mut)
            && write_short(string, key.as_bytes())
            && let Some(colon) = room.get_mut(start + key.len() + 2)
        {
            *colon = b':';
            if let Comma::Present = comma {
                room[0] = b',';
            }
            self.end += start + key.len() + 3;
        } else {
            self.comma(comma);
            self.string(key);
            self.ascii(*b":");
        }
    }

    /// Does the same as [`Room::key`], for the name of a field, which the compiler knows.
    ///
    /// It then settles when it compiles this whether the name needs an escape, and copies it with as few instructions as its
    /// length needs. That only works if this and everything between it and the type is inlined.
    #[expect(clippy::inline_always, reason = "the compiler has to see the name")]
    #[inline(always)]
    pub(in crate::serde::text) fn name(&mut self, comma: Comma, name: &'static str) {
        let start = match comma {
            Comma::Absent => 0,
            Comma::Present => 1,
        };
        let length = start + name.len() + 3;
        if is_plain_name(name)
            && let Some(room) = self.bytes.get_mut(self.end..self.end + length)
            && let [first, ..] = room
        {
            *first = b',';
            if let Some([open, room @ .., close, colon]) = room.get_mut(start..) {
                (*open, *close, *colon) = (b'"', b'"', b':');
                room.copy_from_slice(name.as_bytes());
                self.end += length;
                return;
            }
        }
        self.key(comma, name);
    }

    /// Adds `text` with its escapes, as a part of a string whose quotation marks are written elsewhere.
    pub(in crate::serde::text) fn part_of_a_string(&mut self, text: &str) {
        self.make_room(text.len());
        let behind = self.end + text.len();
        if let Some(room) = self.bytes.get_mut(self.end..behind) {
            match copy_plain(room, text.as_bytes()) {
                Ok(()) => self.end = behind,
                Err(copied) => self.part_with_escapes(text, copied),
            }
        }
    }

    /// Like [`Room::string`], for a string of any length. It's out of line because most strings are short.
    #[inline(never)]
    fn string_of_any_length(&mut self, text: &str) {
        if (SHORT + 1..=MEDIUM).contains(&text.len()) {
            if let Err(copied) = self.plain_string(text, copy_medium) {
                self.string_with_escapes(text, copied);
            }
        } else if text.len() > MEDIUM {
            self.long_string(text);
        } else {
            self.short_string_with_escapes(text);
        }
    }

    /// Like [`Room::string`], for more than [`MEDIUM`] bytes.
    #[inline(never)]
    fn long_string(&mut self, text: &str) {
        if let Err(copied) = self.plain_string(text, copy_long) {
            self.string_with_escapes(text, copied);
        }
    }

    /// Like [`Room::string`], for up to [`SHORT`] bytes that need an escape or didn't fit into the space.
    #[inline(never)]
    fn short_string_with_escapes(&mut self, text: &str) {
        if let Some(room) = self.block()
            && let Some(length) = write_short_escaped(room, text.as_bytes())
        {
            self.end += length;
        } else {
            self.short_string_at_the_end(text);
        }
    }

    /// Like [`Room::string`], for up to [`SHORT`] bytes where the space ends. Without an escape it takes no more space
    /// than its own bytes and the quotation marks.
    #[cold]
    #[inline(never)]
    fn short_string_at_the_end(&mut self, text: &str) {
        if self.plain_string(text, copy_plain).is_err() {
            self.string_with_escapes(text, 0);
        }
    }

    /// Adds `text` with quotation marks if none of its bytes needs an escape. If one does, the error is the one of
    /// [`write_plain`].
    #[inline]
    fn plain_string(&mut self, text: &str, copy: impl FnOnce(&mut [u8], &[u8]) -> Result<(), usize>) -> Result<(), usize> {
        self.make_room(text.len() + 2);
        let behind = self.end + text.len() + 2;
        write_plain(self.bytes.get_mut(self.end..behind).unwrap_or_default(), text.as_bytes(), copy)?;
        self.end = behind;
        Ok(())
    }

    /// Like [`Room::string`], for a string with an escape. There is space for it without the escape. Its first `copied`
    /// bytes are already there, after the position of the opening quotation mark.
    #[inline(never)]
    fn string_with_escapes(&mut self, text: &str, copied: usize) {
        match write_escaped(self.bytes.get_mut(self.end..).unwrap_or_default(), text, copied) {
            Ok(length) => self.end += length,
            Err(Copied { read, written }) => {
                self.end += written;
                self.rest_of_a_string(text.get(read..).unwrap_or_default());
            }
        }
    }

    /// Adds `text` with its escapes and the closing quotation mark.
    #[cold]
    #[inline(never)]
    fn rest_of_a_string(&mut self, text: &str) {
        self.part_with_escapes(text, 0);
        self.ascii(*b"\"");
    }

    /// Adds `text` with its escapes. Its first `copied` bytes are already there.
    ///
    /// It asks for [`BLOCK`] more bytes than the text has. So a vector that a caller has made exactly large enough can
    /// still grow if a string with an escape is at its end.
    #[inline(never)]
    fn part_with_escapes(&mut self, text: &str, copied: usize) {
        let (mut rest, mut copied) = (text, copied);
        while !rest.is_empty() {
            self.make_room(rest.len() + BLOCK);
            let Some(room) = self.bytes.get_mut(self.end..) else { return };
            let Copied { read, written } = copy_escaped(room, rest, copied);
            self.end += written;
            rest = rest.get(read..).unwrap_or_default();
            copied = 0;
        }
    }
}

/// The longest name that [`is_plain_name`] looks at.
const NAME: usize = 32;

/// Whether `name` is short and needs no escape. This works with words, because the compiler can do that by itself for a name
/// that it knows, and not with vectors.
#[expect(clippy::inline_always, reason = "the compiler has to see the name")]
#[inline(always)]
fn is_plain_name(name: &str) -> bool {
    let (words, rest) = name.as_bytes().as_chunks::<8>();
    let mut last = [b' '; 8];
    for (byte, known) in last.iter_mut().zip(rest) {
        *byte = *known;
    }
    name.len() <= NAME && words.iter().chain([&last]).all(|word| stop(*word).is_none())
}
