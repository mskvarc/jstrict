//! Every small change to texts that have everything in them.

use crate::assert_agreement;

/// Texts with every kind of token, in every kind of place.
const TEXTS: [&str; 6] = [
    r#"{"a":[1,-0.5e+10,true],"b\n":{"":null,"\u00e9":"\ud83d\ude00"},"c":[]}"#,
    "[ [ ] , { } ,\t\"a b\" ,\r\n 0 , [ [ 1E9 ] ] , false ]\n",
    r#"{"k/~":{"k/~":{"k":[[],{},"","x"]}},"k":[{"id":1},{"id":2}]}"#,
    "[\"\u{7f}\u{80}\u{7ff}\u{800}\u{ffff}\u{10000}\u{10ffff}\",\"\\\"\\\\\\/\\b\\f\\n\\r\\t\\u0000\"]",
    "[0,-0,0.0,1e0,1E-1,12345678901234567890,0.000001,1.7976931348623157e308]",
    r#"["a string that is longer than one block of 32 bytes","and one with \u0022 in the middle of it, as well"]"#,
];

/// What takes the place of a byte or comes in between two: one of each kind that the grammar tells apart, and bytes that are
/// none of it.
const BYTES: [u8; 28] = *b"{}[]:,\"\\/ \t\n\r\x0b\x00\x1f019-+.eEtu\x80\xc3";

/// Each text that a change at one place makes out of each of the texts. `change` gets what stands on both sides of the place.
fn changed_everywhere(change: impl Fn(&[u8], &[u8], &mut Vec<Vec<u8>>)) -> Vec<Vec<u8>> {
    let mut changed = Vec::new();
    for text in TEXTS.map(str::as_bytes) {
        for place in 0..=text.len() {
            let (front, behind) = text.split_at(place);
            change(front, behind, &mut changed);
        }
    }
    assert!(changed.len() > 300);
    changed
}

/// Each text with every one of the [`BYTES`] in front of or in the place of each byte.
pub(crate) fn with_another_byte_anywhere() -> Vec<Vec<u8>> {
    changed_everywhere(|front, behind, changed| {
        for byte in BYTES {
            changed.push([front, &[byte], behind].concat());
            changed.extend(behind.get(1..).map(|behind| [front, &[byte], behind].concat()));
        }
    })
}

/// Asserts that every parser agrees on each of the texts.
fn assert_agreement_on(texts: &[Vec<u8>]) {
    for text in texts {
        assert_agreement(text);
    }
}

#[test]
fn every_parser_agrees_on_a_text_that_breaks_off_or_starts_anywhere() {
    assert_agreement_on(&changed_everywhere(|front, behind, changed| changed.extend([front.to_vec(), behind.to_vec()])));
}

#[test]
fn every_parser_agrees_on_a_text_with_a_part_missing_anywhere() {
    assert_agreement_on(&changed_everywhere(|front, behind, changed| {
        for length in 1..=6 {
            changed.extend(behind.get(length..).map(|behind| [front, behind].concat()));
        }
    }));
}

#[test]
fn every_parser_agrees_on_a_text_with_a_part_twice_or_in_another_order() {
    assert_agreement_on(&changed_everywhere(|front, behind, changed| {
        for length in 1..=6 {
            let Some((part, behind)) = behind.split_at_checked(length) else { continue };
            changed.push([front, part, part, behind].concat());
            if let Some((next, behind)) = behind.split_at_checked(1) {
                changed.push([front, next, part, behind].concat());
            }
        }
    }));
}

#[test]
fn every_parser_agrees_on_a_text_with_another_byte_anywhere() {
    assert_agreement_on(&with_another_byte_anywhere());
}
