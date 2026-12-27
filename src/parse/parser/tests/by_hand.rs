//! Texts whose nodes and faults are worked out by hand.

use crate::{
    document::{NodeKind, Table},
    parse::{
        ParseErrorKind,
        parser::tests::{assert_fault, nodes, text_of},
    },
};
use alloc::{format, string::String};

/// What the node with this number says: its kind, its bytes, its children, and the number of the node after it.
fn described(table: &Table, node: u32) -> Option<(NodeKind, u32, u32, usize, u32)> {
    let found = table.node(node)?;
    Some((found.kind(), found.start, found.end, table.children(node)?, table.after(node)?))
}

#[test]
fn every_value_and_key_has_a_node_in_the_order_of_the_text() {
    let text = r#" { "a" : [ -0.50E+1 , true ] , "\u00e9\n" : { } , "a" : null , "b":[false,"\\x","y"]} "#;
    let table = nodes(text).unwrap();
    let expected = [
        (NodeKind::Object, 1, 85, 4, 14),
        (NodeKind::Key, 3, 6, 0, 2),
        (NodeKind::Array, 9, 28, 2, 5),
        (NodeKind::Number, 11, 19, 0, 4),
        (NodeKind::True, 22, 26, 0, 5),
        (NodeKind::EscapedKey, 31, 41, 0, 6),
        (NodeKind::Object, 44, 47, 0, 7),
        (NodeKind::Key, 50, 53, 0, 8),
        (NodeKind::Null, 56, 60, 0, 9),
        (NodeKind::Key, 63, 66, 0, 10),
        (NodeKind::Array, 67, 84, 3, 14),
        (NodeKind::False, 68, 73, 0, 12),
        (NodeKind::EscapedString, 74, 79, 0, 13),
        (NodeKind::String, 80, 83, 0, 14),
    ];
    for (node, expected) in (0..).zip(expected) {
        assert_eq!(described(&table, node), Some(expected), "node {node}");
    }
    assert_eq!(described(&table, 14), None);
    let texts = [(1, "a"), (3, "-0.50E+1"), (5, "\u{e9}\n"), (7, "a"), (9, "b"), (12, "\\x"), (13, "y")];
    for (node, expected) in texts {
        assert_eq!(text_of(&table, text, node), Some(expected), "node {node}");
    }
    for node in [0, 2, 4, 6, 8, 10, 11, 14] {
        assert_eq!(text_of(&table, text, node), None, "node {node}");
    }
}

#[test]
fn a_text_is_refused_at_the_first_character_that_cannot_be_there() {
    for (text, offset) in [
        ("nulL", 3),
        ("True", 0),
        ("tru e", 3),
        ("falsy", 4),
        ("nullx", 4),
        ("1 1", 2),
        ("\u{b}1", 0),
        ("\u{feff}1", 0),
        ("[1,\u{e9}]", 3),
        ("n\u{fc}ll", 1),
        ("[1,]", 3),
        ("[,1]", 1),
        ("[1 2]", 3),
        ("[1}", 2),
        ("]", 0),
        ("{1:1}", 1),
        ("{}}", 2),
        (r#"{"a"}"#, 4),
        (r#"{"a" 1}"#, 5),
        (r#"{"a":}"#, 5),
        (r#"{"a":1,}"#, 7),
        (r#"{"a":1]"#, 6),
        (r#"["a":1]"#, 4),
        ("01", 1),
        ("-a", 1),
        ("+1", 0),
        (".1", 0),
        ("1.e1", 2),
        ("1e+-1", 3),
        ("[1.x]", 3),
        ("\"a\tb\"", 2),
        ("{\"a\nb\":1}", 3),
        ("\"\\n\u{1f}\"", 3),
        ("'a'", 0),
        ("1 // one", 2),
    ] {
        assert_fault(text, ParseErrorKind::UnexpectedCharacter, offset);
    }
}

/// The bytes behind the end of a text are zero bytes too.
#[test]
fn a_zero_byte_is_a_character_like_any_other_that_cannot_be_there() {
    for (text, offset) in [
        ("\0", 0),
        ("1\0", 1),
        ("[1]\0", 3),
        ("\"a\"\0", 3),
        ("[1,\0 2]", 3),
        ("[\0]", 1),
        ("{\0}", 1),
        ("{\"a\"\0:1}", 4),
        ("{\"a\":\0}", 5),
        ("{\"a\0\":1}", 3),
        ("\"a\0b\"", 2),
        ("\"\0", 1),
        ("tr\0e", 2),
        ("1.\0", 2),
        ("1 \0", 2),
    ] {
        assert_fault(text, ParseErrorKind::UnexpectedCharacter, offset);
    }
    assert_fault("\"\\\0\"", ParseErrorKind::InvalidEscape, 1);
}

#[test]
fn a_text_that_stops_inside_a_token_is_refused_at_its_end() {
    let complete = [
        "null",
        "true",
        "false",
        r#""0123456789abcdef0123456789abcdef""#,
        r#""\n\u00e9\ud834\udd1e\\""#,
        r#"{"0123456789abcdef0123456789abcdef":[]}"#,
        r#"{"a" : 1}"#,
        r#"{"\u00e9":{}}"#,
        r#"[[], {"a":[1]}]"#,
        "[-0.25e+10]",
    ];
    let step = if cfg!(miri) { 11 } else { 1 };
    for token in complete {
        for distance in (0..=32).step_by(step) {
            let start = " ".repeat(distance);
            for length in 0..token.len() {
                let (beginning, _) = token.split_at(length);
                let text = start.clone() + beginning;
                assert_fault(&text, ParseErrorKind::UnexpectedEnd, text.len());
            }
            assert!(nodes(&(start + token)).is_ok(), "{token}");
        }
    }
    for number in ["-", "1.", "1e", "1e-", "-0.", "12.5E+"] {
        assert_fault(number, ParseErrorKind::UnexpectedEnd, number.len());
    }
}

/// The scans read 8 or 16 bytes at a time, so each length ends at another position in what they read.
#[test]
fn strings_of_every_length_end_where_they_end() {
    let step = if cfg!(miri) { 7 } else { 1 };
    for length in (0..=64).step_by(step) {
        let plain: String = "a\u{e9}/\u{7f}~0 ".chars().cycle().take(length).collect();
        let end = plain.len() + 1;
        let text = format!("\"{plain}\"");
        assert_eq!(text_of(&nodes(&text).unwrap(), &text, 0), Some(&*plain));
        let text = format!("{{\"{plain}\":0}}");
        assert_eq!(text_of(&nodes(&text).unwrap(), &text, 1), Some(&*plain));

        let text = format!("\"{plain}\\n{plain}\"");
        let decoded = format!("{plain}\n{plain}");
        assert_eq!(text_of(&nodes(&text).unwrap(), &text, 0), Some(&*decoded));
        let text = format!("{{\"{plain}\\n{plain}\":0}}");
        assert_eq!(text_of(&nodes(&text).unwrap(), &text, 1), Some(&*decoded));

        assert_fault(&format!("\"{plain}\u{1}\""), ParseErrorKind::UnexpectedCharacter, end);
        assert_fault(&format!("{{\"{plain}\u{1}\":0}}"), ParseErrorKind::UnexpectedCharacter, end + 1);
        assert_fault(&format!("\"{plain}\\x\""), ParseErrorKind::InvalidEscape, end);
        assert_fault(&format!("{{\"{plain}\\x\":0}}"), ParseErrorKind::InvalidEscape, end + 1);
        assert_fault(&format!("\"{plain}"), ParseErrorKind::UnexpectedEnd, end);
        assert_fault(&format!("{{\"{plain}"), ParseErrorKind::UnexpectedEnd, end + 1);
    }
}

#[test]
fn a_container_of_any_depth_gets_back_to_the_one_around_it() {
    let levels: u32 = if cfg!(miri) { 300 } else { 200_000 };
    let count = levels as usize;
    // Every array but the innermost one has another array and a number.
    let text = "[".repeat(count) + "]" + &",1]".repeat(count - 1);
    let table = nodes(&text).unwrap();
    let end = u32::try_from(text.len()).unwrap();
    for level in 0..levels - 1 {
        let expected = (NodeKind::Array, level, end - 3 * level, 2, 2 * levels - 1 - level);
        assert_eq!(described(&table, level), Some(expected));
    }
    assert_eq!(described(&table, levels - 1), Some((NodeKind::Array, levels - 1, levels + 1, 0, levels)));

    let text = r#"{"a":["#.repeat(count) + &"]}".repeat(count);
    let table = nodes(&text).unwrap();
    let end = u32::try_from(text.len()).unwrap();
    for level in 0..levels {
        let object = (NodeKind::Object, 6 * level, end - 2 * level, 1, 3 * levels);
        assert_eq!(described(&table, 3 * level), Some(object));
        assert_eq!(
            described(&table, 3 * level + 1),
            Some((NodeKind::Key, 6 * level + 1, 6 * level + 4, 0, 3 * level + 2))
        );
        let items = usize::from(level + 1 < levels);
        let array = (NodeKind::Array, 6 * level + 5, end - 2 * level - 1, items, 3 * levels);
        assert_eq!(described(&table, 3 * level + 2), Some(array));
    }
    assert_fault(&"[".repeat(count), ParseErrorKind::UnexpectedEnd, count);
}
