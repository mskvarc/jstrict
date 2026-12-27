//! The slow parser that all others are compared with, against the grammar that RFC 8259 prints. So no reading of the standard
//! stands between its text and an answer of jstrict but the one of its notation.
//!
//! The paths of jstrict and the check of UTF-8 are held to the grammars of their standards in the same way.

use std::str::from_utf8;

use jstrict::Value;
use jstrict_oracles::{
    abnf::{Grammar, characters, offsets},
    reference::{self, FaultKind},
};

use crate::{bytes_behind_a_start::STARTS, changed_texts::with_another_byte_anywhere, short_texts::for_every_short_text, utf_8::sequences};

/// The length of the longest texts of every kind of byte.
const LONGEST: usize = if cfg!(debug_assertions) { 3 } else { 4 };

/// How many of the changed texts are passed over for each that is checked, because they are long.
const STEP: usize = if cfg!(debug_assertions) { 20 } else { 1 };

/// Asserts that the slow parser accepts `text` if the grammar does, and else finds the first fault where the grammar has it.
///
/// Two answers are no matter of the grammar. RFC 8259 section 8.2 leaves an escape of half a surrogate pair open, and the slow
/// parser refuses it. And a fault of an escape is the whole escape, so it starts in front of the character that is wrong.
fn assert_grammar(json: &Grammar, text: &[u8]) {
    let Ok(text) = from_utf8(text) else { return };
    let expected = json.matches("JSON-text", &characters(text)).map_err(|characters| offsets(text)[characters]);
    let found = reference::read(text.as_bytes()).map(|_| ());
    let starts_with = |escape: &str, offset| text.get(offset..).is_some_and(|rest| rest.starts_with(escape));
    let agrees = match (expected, found) {
        (Ok(()), Ok(())) => true,
        (Ok(()), Err(fault)) => fault.kind == FaultKind::LoneSurrogate,
        (Err(_), Ok(())) => false,
        (Err(expected), Err(fault)) => match fault.kind {
            FaultKind::Unexpected => fault.offset == expected && expected < text.len(),
            FaultKind::UnexpectedEnd => fault.offset == expected && expected == text.len(),
            FaultKind::InvalidEscape => starts_with("\\", fault.offset) && (1..6).contains(&(expected - fault.offset)),
            FaultKind::LoneSurrogate => starts_with("\\u", fault.offset) && fault.offset < expected,
            FaultKind::InvalidUtf8 | FaultKind::DuplicateKey { .. } | FaultKind::DepthLimit | FaultKind::ValueLimit => false,
        },
    };
    assert!(agrees, "{text:?}: the grammar has {expected:?}, and the slow parser {found:?}");
}

#[test]
fn the_slow_parser_follows_the_grammar_of_the_standard_on_every_short_text() {
    let json = Grammar::json();
    for_every_short_text(LONGEST, |text| assert_grammar(&json, text));
}

#[test]
fn the_slow_parser_follows_the_grammar_of_the_standard_in_every_state() {
    let json = Grammar::json();
    for start in STARTS {
        for byte in 0..=0x7f {
            for end in ["", "]", "\"", "0"] {
                assert_grammar(&json, &[start.as_bytes(), &[byte], end.as_bytes()].concat());
            }
        }
        for character in ['\u{80}', '\u{a0}', '\u{2028}', '\u{feff}', '\u{10ffff}'] {
            assert_grammar(&json, format!("{start}{character}").as_bytes());
        }
    }
}

#[test]
fn the_slow_parser_follows_the_grammar_of_the_standard_on_changed_texts() {
    let json = Grammar::json();
    with_another_byte_anywhere().iter().step_by(STEP).for_each(|text| assert_grammar(&json, text));
}

#[test]
fn the_path_of_a_fault_is_a_json_pointer_by_the_grammar_of_the_standard() {
    let pointer = Grammar::json_pointer();
    let mut longest = 0;
    for text in with_another_byte_anywhere() {
        if let Err(error) = Value::parse(&text) {
            let path = error.location().path_in(&text);
            assert_eq!(
                pointer.matches("json-pointer", &characters(&path)),
                Ok(()),
                "{path:?} in {:?}",
                text.escape_ascii().to_string()
            );
            longest = longest.max(path.len());
        }
    }
    assert!(longest > 10, "no path is longer than {longest} bytes");
}

/// `utf_8` compares jstrict with the check of the standard library.
#[test]
fn the_standard_library_finds_the_faults_that_the_grammar_of_utf_8_has() {
    let utf_8 = Grammar::utf_8();
    for sequence in (1..=3).flat_map(sequences) {
        let bytes: Vec<u32> = sequence.iter().copied().map(u32::from).collect();
        let found = from_utf8(&sequence).map(|_| ()).map_err(|error| {
            let start = error.valid_up_to();
            start..start + error.error_len().unwrap_or(sequence.len() - start)
        });
        // A character that starts wrong is a fault of one byte, and else the fault goes up to the byte that is wrong.
        let agrees = match (utf_8.matches("UTF8-octets", &bytes), &found) {
            (Ok(()), Ok(())) => true,
            (Err(expected), Err(found)) => found.end == expected.max(found.start + 1),
            (Ok(()), Err(_)) | (Err(_), Ok(())) => false,
        };
        assert!(agrees, "{sequence:x?}: {found:?}");
    }
}
