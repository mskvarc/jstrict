//! The vector that a text is written into.
//!
//! All of its bytes are initialized, and a number says where the text in it ends. Writing overwrites the bytes after
//! that end. So every step is a slice access and none of them needs unsafe code. If the length of the vector were the
//! end of the text, every byte that is added would need a check of the capacity.
//!
//! The end is kept in memory. The buffer of the writer has it in a register, but that doesn't work here, because serde
//! calls back into other people's types.
//!
//! A text for a file or a socket is sent there in pieces, and the room is empty after each one. So a position in the
//! text counts from the start of the text and not from the start of the vector.
//!
//! # What is UTF-8
//!
//! [`Room::into_string`] doesn't check the text again, so its bytes have to be UTF-8 no matter what the code around it
//! does. Every method that adds something takes a `&str` or turns what it gets into ASCII, and moves the end past
//! exactly that. [`Room::take_back`] only moves it back to the start of a character. The copies come from
//! [`text_copy`](crate::write::text_copy), which says whether a room has the whole text, and from
//! [`escaped_copy`](crate::write::escaped_copy), which says how much of a text a room has and only counts whole
//! characters.

mod strings;

use crate::{error::Error, write::text_copy::copy};
use alloc::{string::String, vec, vec::Vec};
use core::{mem, str};

/// The space for a short text.
const FIRST: usize = 256;

/// The least space that is added after that. A text that isn't short often ends up more than twice as long.
const NEXT: usize = 768;

/// Whether there is a comma before a part.
#[derive(Clone, Copy, Debug)]
pub(super) enum Comma {
    /// No comma, because it's the first part.
    Absent,
    /// A comma.
    Present,
}

/// Receives the pieces of a long text.
pub(super) trait Output {
    /// Takes the next piece. After an error it doesn't accept any more.
    fn take(&mut self, piece: &[u8]) -> Result<(), Error>;

    /// Reports an error in a part that has partly been sent already. The text can't continue without that part, even if
    /// the type does.
    fn spoil(&mut self, error: &Error);
}

/// A vector with a text in it and space after the text.
pub(super) struct Room<'o> {
    /// The text, and after its end bytes that mean nothing.
    bytes: Vec<u8>,
    /// Where the text ends in the vector.
    end: usize,
    /// Where the text that is written here starts in the vector. What comes before it was there already.
    start: usize,
    /// Where the text goes once there is enough of it. `None` if it stays here.
    output: Option<&'o mut dyn Output>,
    /// The length at which it goes there.
    full: usize,
    /// The length of what has gone there. This can be more than fits into the memory of the target.
    gone: u64,
}

impl<'o> Room<'o> {
    /// Creates a room that continues after the text in `text`.
    pub(super) fn behind(text: Vec<u8>) -> Room<'o> {
        let end = text.len();
        Room {
            bytes: text,
            end,
            start: end,
            output: None,
            full: usize::MAX,
            gone: 0,
        }
    }

    /// Creates a room for a text that goes to `output` whenever a value or a piece of one ends and at least `full`
    /// bytes are waiting.
    #[cfg(feature = "std")]
    pub(super) fn in_front_of(output: &'o mut dyn Output, full: usize) -> Room<'o> {
        Room {
            output: Some(output),
            full,
            ..Room::behind(Vec::new())
        }
    }

    /// Returns the text, if all of it is here and the vector had nothing before it.
    #[expect(unsafe_code, reason = "the methods of this file only add whole characters, so the text needs no other check")]
    pub(super) fn into_string(mut self) -> Option<String> {
        if self.start > 0 {
            return None;
        }
        let text = self.bytes.get(..self.end)?;
        debug_assert!(str::from_utf8(text).is_ok(), "{text:?} is no text");
        let text = self.take_text();
        // SAFETY: the vector was empty at first, or its text has gone to the output. So every byte up to the end was
        // written by the methods of this module. Each of them moves the end past a `&str`, past a part of one that ends
        // with a whole character, or past ASCII, and `text_copy`, `escaped_copy` or a copy of the standard library has
        // written every one of those bytes. `take_back` only cuts off whole characters. This holds whatever a kernel of
        // `scan` answers, as `escaped_copy` explains.
        Some(unsafe { String::from_utf8_unchecked(text) })
    }

    /// Returns the vector with only the text in it. The room is empty afterwards.
    pub(super) fn take_text(&mut self) -> Vec<u8> {
        let mut text = mem::take(&mut self.bytes);
        text.truncate(self.end);
        self.end = 0;
        self.start = 0;
        text
    }

    /// Returns the position where the text ends.
    #[inline]
    pub(super) fn end(&self) -> u64 {
        self.gone + self.end as u64
    }

    /// Returns the index of `position` in the vector, or `None` if it has already gone to the output.
    fn in_the_vector(&self, position: u64) -> Option<usize> {
        usize::try_from(position.checked_sub(self.gone)?).ok()
    }

    /// Removes everything after `position`, which is where the text ended before a part that failed with `error`. If
    /// that text has already gone to the output, the output gets the error instead.
    pub(super) fn take_back(&mut self, position: u64, error: &Error) {
        if let Some(end) = self.in_the_vector(position) {
            let is_whole = self.is_whole_until(end);
            debug_assert!(is_whole, "the text did not end at {position} before");
            if is_whole {
                self.end = end;
            }
        } else if let Some(output) = &mut self.output {
            output.spoil(error);
        }
    }

    /// Whether `end` is inside the text that was written here and doesn't split a character.
    fn is_whole_until(&self, end: usize) -> bool {
        let starts_here = |byte: &u8| byte.is_ascii() || *byte >= 0b1100_0000;
        (self.start..=self.end).contains(&end) && (end == self.end || self.bytes.get(end).is_some_and(starts_here))
    }

    /// Returns the text from `position` on, or `None` if its start has already gone to the output.
    pub(super) fn text_from(&self, position: u64) -> Option<&[u8]> {
        self.bytes.get(self.in_the_vector(position)?..self.end)
    }

    /// Hands the text to the output if there is enough of it. This is called after every item and member, and after
    /// every piece of a text that is displayed.
    #[inline]
    pub(super) fn hand_over_if_full(&mut self) -> Result<(), Error> {
        if self.end < self.full { Ok(()) } else { self.hand_over() }
    }

    /// Hands the text to the output, if there is one.
    #[cold]
    #[inline(never)]
    pub(super) fn hand_over(&mut self) -> Result<(), Error> {
        let (Some(output), Some(text)) = (&mut self.output, self.bytes.get(..self.end)) else {
            return Ok(());
        };
        let taken = output.take(text);
        // This also happens after an error, so that a type that carries on doesn't fill up the memory.
        self.gone += self.end as u64;
        self.end = 0;
        self.start = 0;
        taken
    }

    /// Adds `characters`, which are ASCII. The mask doesn't change any of them. It guarantees ASCII whatever a caller
    /// passes.
    #[inline]
    pub(super) fn ascii<const N: usize>(&mut self, characters: [u8; N]) {
        debug_assert!(characters.is_ascii(), "{characters:?} is more than ASCII");
        let characters = characters.map(|character| character & 0x7f);
        if let Some(room) = self.block() {
            *room = characters;
            self.end += N;
        } else {
            self.ascii_with_more_room(characters);
        }
    }

    /// Adds `text` as it is.
    #[inline]
    pub(super) fn text(&mut self, text: &str) {
        let behind = self.end + text.len();
        if let Some(room) = self.bytes.get_mut(self.end..behind) {
            copy(room, text.as_bytes());
            self.end = behind;
        } else {
            self.text_with_more_room(text);
        }
    }

    /// Adds the comma before a part, if there is one.
    #[inline]
    pub(super) fn comma(&mut self, comma: Comma) {
        match comma {
            Comma::Absent => {}
            Comma::Present => self.ascii(*b","),
        }
    }

    /// Returns the `N` bytes after the text, if there is space for that many.
    #[inline]
    fn block<const N: usize>(&mut self) -> Option<&mut [u8; N]> {
        self.bytes.get_mut(self.end..)?.first_chunk_mut()
    }

    /// Like [`Room::ascii`], when the space has run out.
    #[cold]
    #[inline(never)]
    fn ascii_with_more_room<const N: usize>(&mut self, characters: [u8; N]) {
        self.make_room(N);
        if let Some(room) = self.block() {
            *room = characters;
            self.end += N;
        }
    }

    /// Like [`Room::text`], when the space has run out.
    #[cold]
    #[inline(never)]
    fn text_with_more_room(&mut self, text: &str) {
        self.make_room(text.len());
        let behind = self.end + text.len();
        if let Some(room) = self.bytes.get_mut(self.end..behind) {
            room.copy_from_slice(text.as_bytes());
            self.end = behind;
        }
    }

    /// Makes sure that there is space for `needed` bytes.
    #[inline]
    fn make_room(&mut self, needed: usize) {
        if self.bytes.len() - self.end < needed {
            self.grow(needed);
        }
    }

    /// Adds space for `needed` bytes and more.
    #[cold]
    #[inline(never)]
    fn grow(&mut self, needed: usize) {
        let wanted = length_with_room(self.end, self.end - self.start, needed);
        if self.bytes.capacity() == 0 {
            // This asks for memory that is already zero, so nobody has to set it.
            self.bytes = vec![0; wanted];
            return;
        }
        // If the capacity is large enough, the vector keeps its memory and only more of it gets set. A caller who has
        // reserved exactly the length of the whole text can still get more memory. That happens if a string with an
        // escape ends within the last bytes of it, because copying such a string asks for more space than it may need.
        let has_room = self.end.saturating_add(needed) <= self.bytes.capacity();
        let len = if has_room { wanted.min(self.bytes.capacity()) } else { wanted };
        self.bytes.resize(len, 0);
    }
}

/// Returns the length for a vector with space for `needed` bytes and more after the `end` of a text, of which `written`
/// bytes were written here.
///
/// It adds as much as was written so far, whatever the length or the capacity of the vector is. Otherwise a caller who
/// appends one short text after another to a long vector would have all of its spare capacity set every time.
///
/// On a 32-bit target the sum can be too large for a `usize`, so it stops at the maximum. No vector can be that long,
/// so such a text ends in the panic of `Vec`, the same as wherever else a vector grows too long.
fn length_with_room(end: usize, written: usize, needed: usize) -> usize {
    let least = if written == 0 { FIRST } else { NEXT };
    end.saturating_add(needed.saturating_add(written).max(least))
}

#[cfg(test)]
mod tests {
    use crate::{
        error::Error,
        serde::text::room::{Comma, FIRST, Room, length_with_room},
    };
    use alloc::{format, string::String, vec::Vec};
    use serde_core::ser::Error as _;

    /// Adds something with `add` behind each length of text at which the room can end within it, and expects `added` there.
    fn check(added: &str, add: impl Fn(&mut Room)) {
        // Miri has time for a few of them.
        for spare in (0..added.len() + 20).step_by(if cfg!(miri) { 1 + added.len() / 8 } else { 1 }) {
            let mut text = Vec::with_capacity(4 + spare);
            text.extend_from_slice(b"text");
            let mut room = Room::behind(text);
            add(&mut room);
            // What comes next stands right behind it.
            add(&mut room);
            assert_eq!(String::from_utf8(room.take_text()).unwrap(), format!("text{added}{added}"), "{spare}");
        }
    }

    #[test]
    fn whatever_is_added_stands_behind_the_text_at_any_end_of_the_room() {
        for length in [0, 1, 3, 4, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 70, 127, 128, 129, 200] {
            let text: String = ('a'..='z').cycle().take(length).collect();
            let text = text.as_str();
            check(text, |room| room.text(text));
            check(&format!("\"{text}\""), |room| room.string(text));
            check(&format!("\"{text}\\n\u{e9}\""), |room| room.string(&format!("{text}\n\u{e9}")));
            check(text, |room| room.part_of_a_string(text));
            check(&format!("{text}\\\"{text}"), |room| room.part_of_a_string(&format!("{text}\"{text}")));
            check(&format!("\"{text}\":"), |room| room.key(Comma::Absent, text));
            check(&format!(",\"{text}\":"), |room| room.key(Comma::Present, text));
            check(&format!(",\"{text}\\n\":"), |room| room.key(Comma::Present, &format!("{text}\n")));
        }
        for name in [
            "",
            "a",
            "abcdefg",
            "abcdefgh",
            "abcdefghi",
            "abcdefghijklmnopq",
            "abcdefghijklmnopqrstuvwxyz_\u{e9}678",
            "abcdefghijklmnopqrstuvwxyz_12345678",
        ] {
            check(&format!("\"{name}\":"), |room| room.name(Comma::Absent, name));
            check(&format!(",\"{name}\":"), |room| room.name(Comma::Present, name));
        }
        // An escape in the first word, in a later one and behind the last one.
        for name in ["\"a", "abcdefghi\\", "abcdefghijklmnop\n", "\u{1f}"] {
            let mut escaped = Room::behind(Vec::new());
            escaped.key(Comma::Present, name);
            check(&escaped.into_string().unwrap(), |room| room.name(Comma::Present, name));
        }
        check("[]", |room| room.ascii(*b"[]"));
        // Escapes that take much more room than the text, behind a part without any and at its beginning, and characters that a
        // block ends in.
        for repeat in (1..60).chain([300]).step_by(if cfg!(miri) { 60 } else { 1 }) {
            // The first 64 bytes of the last one end inside of a character.
            for start in ["", &"a".repeat(78), &format!("{}\u{1f600}", "a".repeat(62))] {
                let text = format!("{start}{}", "\u{1}\u{20ac}\"".repeat(repeat));
                let escaped = format!("{start}{}", "\\u0001\u{20ac}\\\"".repeat(repeat));
                check(&format!("\"{escaped}\""), |room| room.string(&text));
                check(&escaped, |room| room.part_of_a_string(&text));
            }
        }
    }

    /// Around the lengths of the copies, with an escape in front of the character, behind it, on both sides and on neither.
    #[test]
    fn a_character_of_several_bytes_stays_whole_at_any_position() {
        for character in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
            for before in (0..=5).chain(11..=17).chain(27..=33).chain(59..=65) {
                for (front, escaped_front) in [("", ""), ("\n", r"\n")] {
                    for (back, escaped_back) in [("", ""), ("\"", r#"\""#), ("\u{e9}abcdefghijklmnopq", "\u{e9}abcdefghijklmnopq")] {
                        let letters = "a".repeat(before);
                        let text = format!("{letters}{front}{character}{back}");
                        let escaped = format!("{letters}{escaped_front}{character}{escaped_back}");
                        let mut room = Room::behind(Vec::new());
                        room.key(Comma::Present, &text);
                        room.string(&text);
                        room.part_of_a_string(&text);
                        room.text(&text);
                        assert_eq!(room.into_string().unwrap(), format!(",\"{escaped}\":\"{escaped}\"{escaped}{text}"));
                    }
                }
            }
        }
    }

    #[test]
    fn the_end_goes_back_only_to_where_a_character_starts() {
        let mut room = Room::behind(b"\xff".to_vec());
        room.text("a\u{1f600}\u{e9}b");
        let ends: Vec<_> = (0..12).filter(|&end| room.is_whole_until(end)).collect();
        assert_eq!(ends, [1, 2, 6, 8, 9]);
        assert_eq!(room.into_string(), None);
    }

    #[test]
    fn a_vector_with_enough_room_stays_where_it_is() {
        let text = Vec::with_capacity(100);
        let place = text.as_ptr();
        let mut room = Room::behind(text);
        (0..10).for_each(|_| room.string("12345678"));
        let text = room.take_text();
        assert_eq!((text.as_ptr(), text.len()), (place, 100));
    }

    #[test]
    fn a_string_without_an_escape_needs_no_more_room_than_it_takes() {
        for length in (0..=200).step_by(if cfg!(miri) { 9 } else { 1 }) {
            let string = "a".repeat(length);
            for add in [Room::string, Room::part_of_a_string] {
                let mut room = Room::behind(Vec::new());
                add(&mut room, &string);
                let written = room.take_text();
                let text = Vec::with_capacity(written.len());
                let (place, capacity) = (text.as_ptr(), text.capacity());
                let mut room = Room::behind(text);
                add(&mut room, &string);
                let text = room.take_text();
                assert_eq!((&text, text.capacity()), (&written, capacity), "{length}");
                assert!(length == 0 || text.as_ptr() == place, "{length}");
            }
        }
    }

    #[test]
    fn room_is_added_for_what_was_written_and_not_for_what_was_there() {
        let mut text = Vec::with_capacity(1 << 20);
        text.resize(1 << 10, b'a');
        let mut room = Room::behind(text);
        room.text("b");
        assert_eq!(room.bytes.len(), (1 << 10) + FIRST);
    }

    #[test]
    fn the_room_for_a_text_that_no_vector_holds_is_never_less_than_it_needs() {
        assert_eq!(length_with_room(0, 0, 3), 256);
        assert_eq!(length_with_room(1_024, 0, 3), 1_024 + 256);
        assert_eq!(length_with_room(300, 300, 3), 300 + 768);
        assert_eq!(length_with_room(2_000, 2_000, 3), 4_003);
        // The longest text there is, and up to as much again behind it.
        let most = isize::MAX.unsigned_abs();
        for (end, written, needed) in [
            (most, most, most),
            (most, most, 3),
            (most, most, 1),
            (most, 0, most),
            (most / 2 + 1, most / 2 + 1, most),
        ] {
            assert!(length_with_room(end, written, needed) > most, "{end}, {written}, {needed}");
        }
        assert_eq!(length_with_room(most, most, most), usize::MAX);
    }

    #[test]
    fn a_text_whose_end_is_missing_is_none() {
        let mut room = Room::behind(Vec::new());
        room.text("[1,2]");
        room.bytes.truncate(3);
        assert_eq!(room.into_string(), None);
    }

    #[test]
    fn a_position_counts_from_the_beginning_of_a_text_of_any_length() {
        let mut room = Room::behind(Vec::new());
        room.gone = u64::from(u32::MAX);
        room.text("ab");
        let position = room.end();
        room.text("cd");
        assert_eq!((position, room.text_from(position)), ((1 << 32) + 1, Some(&b"cd"[..])));
        room.take_back(position, &Error::custom("no text for this"));
        assert_eq!(room.take_text(), b"ab");
    }
}
