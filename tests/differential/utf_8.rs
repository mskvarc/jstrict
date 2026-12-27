//! Sequences of bytes that are or are not UTF-8, in a string and in front of it, at both sides of the end of a block.

use std::str::from_utf8;

use jstrict::{Document, ParseErrorKind};

use crate::assert_agreement;

/// The first and the last byte of each range in RFC 3629 section 4, those beside them, and three that end or break a string.
const BYTES: [u8; 27] = [
    0x00, b'"', b'\\', 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0, 0xc1, 0xc2, 0xdf, 0xe0, 0xe1, 0xec, 0xed, 0xee, 0xef, 0xf0, 0xf1, 0xf3, 0xf4, 0xf5,
    0xf8, 0xff,
];

/// How many bytes stand between the quote and the sequence. They put it into the first block of 16 bytes, across the end of
/// one, and across the end of the fourth.
const PLACES: [usize; 4] = [0, 12, 14, 61];

/// The length of the longest sequences. The longest character has 4 bytes.
const LONGEST: u32 = if cfg!(debug_assertions) { 3 } else { 4 };

/// Every sequence of `length` of the [`BYTES`].
pub(crate) fn sequences(length: u32) -> impl Iterator<Item = Vec<u8>> {
    (0..BYTES.len().pow(length)).map(move |number| (0..length).map(|place| BYTES[number / BYTES.len().pow(place) % BYTES.len()]).collect())
}

/// Checks that jstrict calls the bytes a fault that the standard library does, if that is the first one. The standard library
/// follows the practice of Unicode 16 section 3.9 for how many bytes belong together.
fn assert_span(text: &[u8]) {
    let Err(error) = Document::parse(text) else {
        assert!(from_utf8(text).is_ok(), "{:?}", text.escape_ascii().to_string());
        return;
    };
    if error.kind() == ParseErrorKind::InvalidUtf8 {
        let expected = from_utf8(text).unwrap_err();
        let length = expected.error_len().unwrap_or(text.len() - expected.valid_up_to());
        let start = expected.valid_up_to();
        assert_eq!(error.location().span().range(), start..start + length, "{:?}", text.escape_ascii().to_string());
    }
}

#[test]
fn every_parser_agrees_on_every_sequence_of_bytes_in_a_string() {
    for sequence in (1..=LONGEST.min(3)).flat_map(sequences) {
        for place in PLACES {
            assert_agreement(&[b"[\"", &*vec![b'a'; place], &sequence, b"\"]"].concat());
        }
    }
}

#[test]
fn the_bytes_that_are_not_utf_8_are_those_that_the_standard_library_finds() {
    for sequence in (1..=LONGEST).flat_map(sequences) {
        for place in PLACES {
            let string = [b"\"", &*vec![b'a'; place], &sequence].concat();
            assert_span(&[&string, &b"\""[..]].concat());
            // The text can also end in the middle of a character.
            assert_span(&string);
        }
        assert_span(&sequence);
        assert_span(&[b"{\"a\":1,", &*sequence].concat());
    }
}
