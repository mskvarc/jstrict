//! Every method with the end of the text at each position in front of the end of the room.

use crate::write::{
    buffer::{BLOCK, Buffer, ROOM, TOKENS},
    text_copy::{MEDIUM, SHORT},
};
use alloc::{format, string::String, vec::Vec};
use core::{fmt, str};

/// The pieces that a buffer has handed over.
#[derive(Default)]
struct Pieces(Vec<String>);

impl fmt::Write for Pieces {
    fn write_str(&mut self, piece: &str) -> fmt::Result {
        assert!(str::from_utf8(piece.as_bytes()).is_ok(), "a piece ends inside of a character");
        self.0.push(piece.into());
        Ok(())
    }
}

/// Starts with `start` letters, adds something with `add`, and expects `added` behind them.
fn check(start: usize, added: &str, add: impl for<'r> FnOnce(Buffer<'r>, &mut Pieces) -> Result<Buffer<'r>, fmt::Error>) {
    let mut pieces = Pieces::default();
    // What is behind the end is no text, and never goes out.
    let mut room = [0xff; ROOM];
    let buffer = Buffer::new(&mut room).fill(&mut pieces, b'a', start).unwrap();
    let buffer = add(buffer, &mut pieces).unwrap();
    // What comes next stands right behind it.
    let buffer = buffer.ascii(&mut pieces, *b"!").unwrap();
    assert_eq!(buffer.finish(&mut pieces), Ok(()));
    let text = pieces.0.concat();
    let expected = format!("{}{added}!", "a".repeat(start));
    assert!(text == expected, "{start} letters and {added:?} give {text:?}");
}

/// The positions of the end from which a token can fail to fit.
fn starts() -> impl Iterator<Item = usize> {
    // Miri has time for a few of them.
    (ROOM - 2 * TOKENS..=ROOM).step_by(if cfg!(miri) { 41 } else { 1 })
}

/// Lengths of texts on both sides of each length at which the way to copy one changes.
fn lengths() -> impl Iterator<Item = usize> {
    let long = [
        BLOCK + 1,
        47,
        48,
        49,
        MEDIUM - 1,
        MEDIUM,
        MEDIUM + 1,
        2 * MEDIUM - 1,
        2 * MEDIUM,
        2 * MEDIUM + 1,
        200,
    ];
    (0..=2 * SHORT + 1).chain(long).step_by(if cfg!(miri) { 3 } else { 1 })
}

#[test]
fn a_text_of_any_length_is_added_at_any_position() {
    let source = "[0,\u{e9}bcdefghijklmnopqrstuvwxyz\u{1f600}0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ]";
    for start in starts() {
        for length in lengths() {
            let text: String = ('b'..='z').cycle().take(length).collect();
            let text = text.as_str();
            check(start, text, |buffer, out| buffer.text(out, text));
            check(start, &format!("\"{text}\""), |buffer, out| buffer.string(out, text));
            // The parts at the end of a source have less behind them than is copied at once.
            for range in [
                3..source.floor_char_boundary(3 + length),
                source.ceil_char_boundary(source.len().saturating_sub(length))..source.len(),
            ] {
                check(start, source.get(range.clone()).unwrap(), |buffer, out| buffer.part(out, source, range));
            }
        }
        check(start, "[]", |buffer, out| buffer.ascii(out, *b"[]"));
        check(start, "[]", |buffer, out| buffer.with_room(out)?.ascii(out, *b"[]"));
    }
}

#[test]
fn a_string_with_an_escape_at_any_position_is_added_at_any_position() {
    for start in starts().step_by(7) {
        for length in lengths() {
            for position in (0..=length).step_by(if cfg!(miri) { 13 } else { 1 }) {
                let (front, back) = ("b".repeat(position), "c".repeat(length - position));
                let written = format!("\"{front}\\n\u{e9}\\u0000{back}\"");
                check(start, &written, |buffer, out| buffer.string(out, &format!("{front}\n\u{e9}\0{back}")));
            }
        }
    }
}

/// The copy of the first 64 bytes ends inside of a character, and the escape behind it finds the end of the room at any
/// position.
#[test]
fn a_character_across_the_first_64_bytes_stays_whole_at_any_position() {
    for character in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
        for front in MEDIUM + 1 - character.len()..MEDIUM {
            let front = format!("{}{character}", "b".repeat(front));
            for start in (ROOM - 200..=ROOM).step_by(if cfg!(miri) { 41 } else { 1 }) {
                check(start, &format!("\"{front}\\n\u{e9}\""), |buffer, out| {
                    buffer.string(out, &format!("{front}\n\u{e9}"))
                });
            }
        }
    }
}

#[test]
fn a_text_longer_than_the_room_is_added_at_any_position() {
    let lengths = [ROOM - 1, ROOM, ROOM + 1, 3 * ROOM];
    for start in [0, 1, ROOM - 1, ROOM] {
        for length in lengths {
            let text = "b".repeat(length);
            check(start, &text, |buffer, out| buffer.text(out, &text));
            check(start, &text, |buffer, out| buffer.fill(out, b'b', length));
            check(start, &format!("\"{text}\""), |buffer, out| buffer.string(out, &text));
            // An escape in front of a part that is longer than the room, one behind it, and more of them than fit.
            check(start, &format!("\"\\n{text}\\t\u{e9}\""), |buffer, out| {
                buffer.string(out, &format!("\n{text}\t\u{e9}"))
            });
            let (many, written) = ("\u{1}\u{1f600}\"".repeat(length / 6), "\\u0001\u{1f600}\\\"".repeat(length / 6));
            check(start, &format!("\"{written}\""), |buffer, out| buffer.string(out, &many));
        }
    }
}

#[test]
fn a_range_that_is_no_part_of_the_source_is_an_error() {
    let mut pieces = Pieces::default();
    for range in [0..1, 1..3, 2..4] {
        assert!(Buffer::new(&mut [0; ROOM]).part(&mut pieces, "\u{e9}a", range).is_err());
    }
}
