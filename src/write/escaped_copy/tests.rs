//! The copies against a reference that goes from one character to the next.

use crate::{
    scan::{WIDTH, stops::Stops},
    write::{
        escape::ESCAPES,
        escaped_copy::{BLOCK, Block, Copied, copy_escaped, write_escaped, write_short_escaped},
    },
};
use alloc::{format, string::String, vec, vec::Vec};
use jstrict_oracles::pairs::Random;

/// `text` with the escapes that RFC 8785 section 3.2.2.2 wants, for the characters that RFC 8259 section 7 names.
fn escaped(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '"' => r#"\""#.into(),
            '\\' => r"\\".into(),
            '\u{8}' => r"\b".into(),
            '\t' => r"\t".into(),
            '\n' => r"\n".into(),
            '\u{c}' => r"\f".into(),
            '\r' => r"\r".into(),
            '\0'..='\u{1f}' => format!("\\u{:04x}", u32::from(character)),
            other => String::from(other),
        })
        .collect()
}

/// Copies `text` into a room of `size` bytes, where its first `copied` bytes stand already, and expects a part that is right.
fn check(text: &str, size: usize, copied: usize) -> Copied {
    let mut room = vec![0xff; size];
    room[..copied].copy_from_slice(&text.as_bytes()[..copied]);
    let done = copy_escaped(&mut room, text, copied);
    let read = text.get(..done.read).expect("a character is read in part");
    assert_eq!(
        str::from_utf8(&room[..done.written]),
        Ok(escaped(read).as_str()),
        "{text:?} in {size} bytes behind {copied}"
    );
    done
}

/// Texts of letters and of characters of several bytes, with escapes at one position, at many or at all of them.
fn texts() -> Vec<String> {
    let mut texts = Vec::new();
    // Miri has time for a few of them.
    for length in (0..=100).chain([127, 128, 129, 200]).step_by(if cfg!(miri) { 13 } else { 1 }) {
        let letters: String = ('a'..='z').cycle().take(length).collect();
        texts.push("\u{1f600}\u{e9}".repeat(length / 6));
        texts.push("\u{1}".repeat(length));
        texts.push("\\\u{20ac}\"".repeat(length / 5));
        for position in (0..length).step_by(if cfg!(miri) { 7 } else { 1 }) {
            let (front, back) = letters.split_at(position);
            texts.push(format!("{front}\n{back}"));
            texts.push(format!("{front}\"\u{1f}{back}\\"));
        }
        texts.push(letters);
    }
    texts
}

/// What stands in a string for a byte: its escape if it needs one, and the byte itself if not.
fn written_for(byte: u8) -> Vec<u8> {
    if byte.is_ascii() {
        escaped(&String::from(char::from(byte))).into_bytes()
    } else {
        vec![byte]
    }
}

#[test]
fn every_byte_is_written_as_its_escape_or_as_it_is() {
    for byte in 0..=0xff_u8 {
        let escape = ESCAPES[usize::from(byte)];
        assert_eq!(escape.bytes()[..escape.length()], written_for(byte), "{byte:#x}");
    }
}

/// The marks here are random, so most are at a byte that needs no escape, and many bytes that need one have none. The text
/// is one of whole characters all the same, which is what the writer takes it for without another look.
#[test]
fn no_position_that_a_kernel_could_give_loses_a_byte() {
    let texts = [
        "\u{a2}",
        "\u{a2}\u{20ac}\"\u{1f600}\n\\a",
        "\u{1f600}\u{1f600}\u{1f600}\u{1f600}",
        "abcdefghijklmnop",
        "\u{5dc}\u{0}\u{e9}",
    ];
    let mut random = Random::new(6);
    for text in texts {
        for _ in 0..if cfg!(miri) { 10 } else { 5_000 } {
            let marks = u64::from_le_bytes([(); 8].map(|()| u8::try_from(random.below(0x100)).unwrap()));
            let expected: Vec<u8> = text
                .bytes()
                .enumerate()
                .flat_map(|(position, byte)| {
                    if marks >> (position * WIDTH) & 1 == 1 {
                        written_for(byte)
                    } else {
                        vec![byte]
                    }
                })
                .collect();
            let block = Block {
                stops: Stops::new(marks).within(text.len()),
                ..Block::of(text.as_bytes(), 0).unwrap()
            };
            let mut room = [0xff; BLOCK];
            let written = block.write(&mut room, 0).unwrap();
            assert_eq!(room[..written], expected, "{text:?}, {marks:x}");
            assert!(str::from_utf8(&room[..written]).is_ok(), "{text:?}, {marks:x}");
        }
    }
}

#[test]
fn a_text_is_copied_to_its_end_where_the_room_is_enough() {
    for text in texts() {
        let done = check(&text, escaped(&text).len() + BLOCK, 0);
        assert_eq!(done.read, text.len(), "{text:?}");
    }
}

/// The room can end at any position of a block, of an escape and of a character.
#[test]
fn what_is_copied_into_too_small_a_room_is_right_and_ends_with_a_whole_character() {
    for text in [
        "\u{e9}\u{20ac}\u{1f600}a".repeat(12),
        "ab\"\u{20ac}\u{1}".repeat(15),
        "\\".repeat(90),
        "abcdefg".repeat(20),
    ] {
        for size in (0..=escaped(&text).len() + BLOCK).step_by(if cfg!(miri) { 29 } else { 1 }) {
            let done = check(&text, size, 0);
            // A caller that has made this much room comes further, so it does not ask for more without end.
            assert!(size < BLOCK || done.read > 12, "{text:?} in {size} bytes");
        }
    }
}

#[test]
fn the_copy_goes_on_behind_what_is_there_already() {
    for start in (0..=130).step_by(if cfg!(miri) { 17 } else { 1 }) {
        for behind in ["", "\"", "a", "\n\u{e9}", "abcdefghijklmnopq\\abcdefghijklmnopqrstuvw\u{1f600}"] {
            let text = format!("{}{behind}", "b".repeat(start));
            assert_eq!(check(&text, escaped(&text).len() + BLOCK, start).read, text.len());
        }
    }
}

/// A caller copies 64 bytes at a time, so what is there already can end inside of a character. If the room holds no block
/// behind it, the part goes back to where the character starts.
#[test]
fn a_part_that_ends_inside_of_a_character_goes_back_to_its_beginning() {
    for character in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
        for front in 65 - character.len()..64 {
            let text = format!("{}{character}\"{}", "a".repeat(front), "b".repeat(20));
            for size in (64..64 + BLOCK).step_by(if cfg!(miri) { 37 } else { 1 }) {
                assert_eq!(check(&text, size, 64).read, front, "{text:?} in {size} bytes");
            }
            assert_eq!(check(&text, 64 + 2 * BLOCK, 64).read, text.len(), "{text:?}");
        }
    }
}

/// The room can end at any position of the string, and also right in front of its last quotation mark.
#[test]
fn a_string_is_written_with_both_quotation_marks_or_ends_with_a_whole_character() {
    for text in ["\n", "\u{e9}\"\u{20ac}", "abcdefghijklmnopqrstuvwxyz\u{1f600}\\"] {
        let whole = format!("\"{}\"", escaped(text));
        for size in 1..whole.len() + BLOCK {
            let mut room = vec![0xff; size];
            match write_escaped(&mut room, text, 0) {
                Ok(length) => assert_eq!(str::from_utf8(&room[..length]), Ok(whole.as_str())),
                Err(Copied { read, written }) => {
                    let part = format!("\"{}", escaped(text.get(..read).unwrap()));
                    assert_eq!(str::from_utf8(&room[..written]), Ok(part.as_str()), "{size}");
                }
            }
        }
        assert_eq!(write_escaped(&mut vec![0xff; whole.len() + BLOCK], text, 0).ok(), Some(whole.len()));
    }
}

#[test]
fn a_short_string_is_written_with_its_quotation_marks() {
    for text in texts() {
        let mut room = [0xff; 2 + BLOCK];
        let written = write_short_escaped(&mut room, text.as_bytes()).map(|length| &room[..length]);
        let expected = format!("\"{}\"", escaped(&text));
        assert_eq!(written, (1..=16).contains(&text.len()).then_some(expected.as_bytes()), "{text:?}");
    }
}

#[test]
fn random_texts_are_copied_right() {
    const PARTS: [&str; 12] = [
        "a",
        "bc",
        "defghijkl",
        "\"",
        "\\",
        "\n",
        "\0",
        "\u{1f}",
        "\u{7f}",
        "\u{e9}",
        "\u{20ac}",
        "\u{1f600}",
    ];
    let mut random = Random::new(2);
    for _ in 0..if cfg!(miri) { 50 } else { 100_000 } {
        // Few or many of the parts that need an escape.
        let kinds = [PARTS.len(), 4, 3][random.below(3)];
        let text: String = (0..random.below(40)).map(|_| PARTS[random.below(kinds)]).collect();
        let enough = escaped(&text).len() + BLOCK;
        assert_eq!(check(&text, enough, 0).read, text.len());
        check(&text, random.below(enough), 0);
    }
}
