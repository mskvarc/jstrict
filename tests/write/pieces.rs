//! A text goes to its output in pieces of about two kilobytes. These texts have each kind of token at each place around the
//! end of a piece.

use jstrict::{Document, Value};
use jstrict_oracles::{
    layout::{self, Layout},
    reference,
};

/// Tokens of every length that the writer treats in its own way, as the items of an array.
const ITEMS: &str = concat!(
    r#"0,-1.5,12345678,123456789012,1234567890123456,12345678901234567,1.5e300,123456789012345678901234567890123,"#,
    r#"null,true,false,[],{},"","a","ab","abc","abcd","abcdefg","abcdefgh","abcdefghi","abcdefghijklmno","abcdefghijklmnop","#,
    r#""abcdefghijklmnopq","abcdefghijklmnopqrstuvwxyzabcdefgh","é","aé","日本語","𝄞𝄞𝄞𝄞𝄞","a\nb","\"","\\\u0000abcdefghijklmnopq","#,
    r#"{"a":1,"abcdefghijklmnopq":[[2],{"\t":3}]},[[[[[[[[[[{"é":[]}]]]]]]]]]]"#,
);

#[test]
fn every_token_can_stand_at_the_end_of_a_piece() {
    // With these steps each byte of the items is in turn the first one of a piece.
    for padding in (1_300..2_100).step_by(if cfg!(debug_assertions) { 7 } else { 1 }) {
        let text = format!("[\"{}\",{ITEMS}]", "a".repeat(padding));
        let events = reference::read(text.as_bytes()).unwrap().events;
        let value = Value::parse(&text).unwrap();
        assert!(value.to_string() == text, "{padding}");
        let indented = layout::write(&events, Layout::Indented).unwrap();
        assert!(format!("{value:#}") == indented, "{padding}");
        // The source of this document is not compact, so each token is copied by itself.
        let document = Document::parse(&indented).unwrap();
        assert!(document.to_string() == text && format!("{document:#}") == indented, "{padding}");
    }
}

#[test]
fn a_string_can_be_longer_than_a_piece() {
    for length in [2_000, 2_045, 2_046, 2_047, 2_048, 2_049, 4_096, 100_000] {
        for (character, escape) in [("a", "a"), ("é", "é"), ("\n", "\\n"), ("\u{1}", "\\u0001"), ("a\"", "a\\\"")] {
            let count = length / character.len();
            let value = Value::from([character.repeat(count), String::new()].map(Value::from).to_vec());
            let expected = format!("[\"{}\",\"\"]", escape.repeat(count));
            assert!(value.to_string() == expected, "{length} bytes of {character:?}");
            assert!(
                Document::parse(format!(" {expected}")).unwrap().to_string() == expected,
                "{length} bytes of {character:?}"
            );
        }
    }
}
