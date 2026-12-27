//! What a text says does not depend on what is around it. So the same text in a larger one has the same value and the same
//! fault, at a place and with a path that can be worked out. No other parser is needed to know them.

use jstrict::{Document, Location, ParseError, Value};
use proptest::prelude::*;

use crate::limits::{change, texts, value};

/// The bytes that end a number or a literal name.
const ENDS: &[u8] = b"\",:[]{} \t\n\r";

/// What is put around a text, and the path to the text in it.
const AROUND: [(&str, &str, &str); 4] = [
    ("[0,\n", "]", "/1"),
    ("{\"k/~\":", "}", "/k~1~0"),
    (" [ [ ] , { \"\": [ {} , ", " ] } ]", "/1//1"),
    ("{\"a\":0,\"a\":", ",\"b\":1}", "/a"),
];

/// Where a place in a text is after `front` has come in front of the text.
fn moved(front: &str, at: Location) -> (usize, usize, usize) {
    let (lines, last) = front
        .rsplit_once('\n')
        .map_or((0, front), |(lines, last)| (lines.matches('\n').count() + 1, last));
    let column = if at.line() == 1 { at.column() + last.chars().count() } else { at.column() };
    (at.line() + lines, column, at.span().start() + front.len())
}

/// The line, the column and the offset of a place.
fn place(at: Location) -> (usize, usize, usize) {
    (at.line(), at.column(), at.span().start())
}

/// Whether the fault stands behind a value that is whole, so that it is a fault of what is around the value.
fn is_behind_the_value(text: &[u8], error: &ParseError) -> bool {
    let start = error.location().span().start();
    let is_part_of_a_word = text.get(start).is_some_and(|byte| !ENDS.contains(byte)) && text[..start].last().is_some_and(u8::is_ascii_alphanumeric);
    Value::parse(&text[..start]).is_ok() && !is_part_of_a_word
}

/// Spaces, tabs and line feeds between all tokens of a text without whitespace, as many as `count` says for each place.
fn spread(text: &str, mut count: impl FnMut() -> usize) -> String {
    let mut spread = String::new();
    let (mut is_in_a_string, mut is_escaped) = (false, false);
    for character in text.chars() {
        let is_structural = !is_in_a_string && "{}[]:,".contains(character);
        if is_structural {
            spread.extend("\n \t\r".chars().cycle().take(count()));
        }
        spread.push(character);
        if is_structural {
            spread.extend(" \r\n\t".chars().cycle().take(count()));
        }
        if character == '"' && !is_escaped {
            is_in_a_string = !is_in_a_string;
        }
        is_escaped = character == '\\' && !is_escaped;
    }
    spread
}

proptest! {
    #![proptest_config(texts())]

    #[test]
    fn a_value_is_the_same_in_a_larger_text(text in value()) {
        let (alone, whole) = (Value::parse(&text).unwrap(), Document::parse(&text).unwrap());
        for (front, behind, path) in AROUND {
            let larger = [front, &text, behind].concat();
            let document = Document::parse(&larger).unwrap();
            let start = whole.root().location().unwrap();
            let mut walk = document.walk();
            let found = walk.find(|value| value.location().map(place) == Some(moved(front, start))).unwrap();
            prop_assert!(found.is_identical(&alone), "{} in {}", found, larger);
            prop_assert_eq!(walk.path(), path);
        }
    }

    #[test]
    fn a_fault_is_the_same_in_a_larger_text(text in value(), change in change()) {
        let Some((place_of_change, length, piece)) = change else { return Ok(()) };
        let mut text = text.into_bytes();
        let start = text.len() * place_of_change / 1000;
        let end = (start + length).min(text.len());
        text.splice(start..end, piece.bytes());
        let Err(alone) = Value::parse(&text) else { return Ok(()) };
        if is_behind_the_value(&text, &alone) {
            return Ok(());
        }
        for (front, _, path) in AROUND {
            let larger = [front.as_bytes(), &text].concat();
            let error = Value::parse(&larger).unwrap_err();
            prop_assert_eq!(error.kind(), alone.kind());
            prop_assert_eq!(place(error.location()), moved(front, alone.location()));
            prop_assert_eq!(error.location().path_in(&larger), format!("{path}{}", alone.location().path_in(&text)), "{}", larger.escape_ascii());
        }
    }

    /// RFC 8259 section 2: "Insignificant whitespace is allowed before or after any of the six structural characters."
    #[test]
    fn whitespace_between_the_tokens_changes_only_the_places(text in value(), seed in any::<u64>()) {
        let value = Value::parse(&text).unwrap();
        let compact = value.to_string();
        let mut bits = seed;
        let spread = spread(&compact, || {
            bits = bits.rotate_left(7).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            usize::try_from(bits % 12).unwrap().saturating_sub(4)
        });
        let document = Document::parse(&spread).unwrap();
        prop_assert!(document.root().is_identical(&value), "{} and {}", spread, compact);
        prop_assert_eq!(document.to_string(), &*compact);
        let paths = |document: &Document| {
            let mut walk = document.walk();
            let mut paths = Vec::new();
            while walk.next().is_some() {
                paths.push(walk.path());
            }
            paths
        };
        prop_assert_eq!(paths(&document), paths(&Document::parse(&compact).unwrap()));
    }
}
