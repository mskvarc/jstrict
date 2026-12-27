//! A document and a value from texts that are changed at random, which go through one core.

use crate::parse::{
    limits::Limits,
    read::{read_document, read_value},
};
use alloc::{borrow::ToOwned, string::String, vec::Vec};
use jstrict_oracles::pairs::Random;

/// Texts with every kind of token.
const SEEDS: [&str; 6] = [
    r#" { "a" : [ 1 , 2.5e-3 , { } , [ ] , "x\n\u00e9\ud83d\ude00" , "0123456789abcdef0123456789" ] , "a" : -0 } "#,
    r#"["12345678","1234567","123456789012345","1234567890123456",123456789012345678901234567890]"#,
    r#"{"id":"urn:ngsi-ld:Building:1","type":"Building","name":{"type":"Property","value":"caf\u00e9"},"floors":[1,2,30]}"#,
    "[null,true,false,\"\\\"\\\\\\/\\b\\f\\n\\r\\t\",\"\u{e9}\u{4e2d}\u{1f600}\",[[[[]]]],{\"\":{\"\":0}}]",
    "{\n  \"a long key with \\u0022 in it\": [\n    -0.0,\n    1E+400,\n    \"\"\n  ],\r\n\t\"b\"\t:\t{}\n}\n",
    r#""\uD834\uDD1E\u12aB""#,
];

/// Pieces that go into a text: those that mean something to the parser, and those that look like them.
const PIECES: [&str; 40] = [
    "\"",
    "\\",
    "{",
    "}",
    "[",
    "]",
    ":",
    ",",
    "0",
    "1",
    "9",
    "-",
    "+",
    ".",
    "e",
    "E",
    "t",
    "true",
    "false",
    "null",
    " ",
    "\n",
    "\t",
    "\r",
    "\0",
    "\u{1f}",
    "\u{7f}",
    "\u{e9}",
    "\u{1f600}",
    "/",
    "u",
    "\\u",
    "\\uD800",
    "\\uDC00",
    "\\u0000",
    "\\n",
    "abcdefgh",
    "12345678",
    "\"\"",
    "\u{a0}",
];

/// A text of [`SEEDS`] with one to three changes.
pub(super) fn changed(random: &mut Random) -> String {
    let mut text = SEEDS[random.below(SEEDS.len())].to_owned();
    for _ in 0..=random.below(3) {
        let positions: Vec<usize> = text.char_indices().map(|(position, _)| position).chain([text.len()]).collect();
        let position = positions[random.below(positions.len())];
        match random.below(4) {
            0 => text.insert_str(position, PIECES[random.below(PIECES.len())]),
            1 => text.truncate(position),
            2 => {
                let end = positions[random.below(positions.len())];
                text.replace_range(position.min(end)..position.max(end), PIECES[random.below(PIECES.len())]);
            }
            _ => {
                if position < text.len() {
                    text.remove(position);
                }
            }
        }
    }
    text
}

/// Whether `text` is JSON, as a document and as a value.
fn is_json(text: &str) -> bool {
    let document = read_document(text.as_bytes(), Limits::NONE);
    let value = read_value(text.as_bytes(), Limits::NONE);
    match (&document, &value) {
        (Ok(document), Ok(value)) => assert!(value.is_identical(document), "{text:?}"),
        (_, _) => assert_eq!(document.as_ref().err(), value.as_ref().err(), "{text:?}"),
    }
    value.is_ok()
}

#[test]
fn a_changed_text_gives_a_document_and_a_value_the_same_answer() {
    let texts = if cfg!(miri) { 60 } else { 100_000 };
    let mut random = Random::new(1);
    let mut accepted = 0;
    for text in SEEDS {
        assert!(is_json(text), "{text}");
    }
    for _ in 0..texts {
        accepted += usize::from(is_json(&changed(&mut random)));
    }
    assert!(accepted > texts / 50, "{accepted} of {texts} texts are JSON");
}
