//! The message of every class of fault, and its location on every kind of line.

use crate::{
    location::Location,
    parse::{
        ParseError,
        ParseErrorKind,
        ParseOptions,
        fault::{Fault, FaultKind},
        limits::Limits,
    },
};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// The error of `text`, with the limits that `FAULTS` has examples of.
fn error(text: &[u8]) -> ParseError {
    let options = ParseOptions::new().reject_duplicate_keys().max_depth(2).max_values(8);
    options.parse_value(text).expect_err(&String::from_utf8_lossy(text))
}

/// A text, its kind of error, the bytes that the error is about, and its message without the location.
type Example<'a> = (&'a [u8], ParseErrorKind, (usize, usize), &'a str);

/// One text or more for each thing that can be wrong. No text has a line feed in front of its fault.
#[rustfmt::skip]
const FAULTS: &[Example<'_>] = &[
    // What ends too early.
    (b"", ParseErrorKind::UnexpectedEnd, (0, 0), "expected a value, found the end of the text"),
    (b"[", ParseErrorKind::UnexpectedEnd, (1, 1), "expected a value or ']', found the end of the text"),
    (b"[1", ParseErrorKind::UnexpectedEnd, (2, 2), "expected ',' or ']', found the end of the text"),
    (b"[1, ", ParseErrorKind::UnexpectedEnd, (4, 4), "expected a value after ',', found the end of the text"),
    (b"{", ParseErrorKind::UnexpectedEnd, (1, 1), "expected a key in double quotes or '}', found the end of the text"),
    (br#"{"a""#, ParseErrorKind::UnexpectedEnd, (4, 4), "expected ':' after the key, found the end of the text"),
    (br#"{"a":"#, ParseErrorKind::UnexpectedEnd, (5, 5), "expected a value after ':', found the end of the text"),
    (br#"{"a":1"#, ParseErrorKind::UnexpectedEnd, (6, 6), "expected ',' or '}', found the end of the text"),
    (br#"{"a":1,"#, ParseErrorKind::UnexpectedEnd, (7, 7), "expected a key in double quotes after ',', found the end of the text"),
    (b"nul", ParseErrorKind::UnexpectedEnd, (3, 3), "expected null, found the end of the text"),
    (b"-", ParseErrorKind::UnexpectedEnd, (1, 1), "expected a digit, found the end of the text"),
    (br#""abc"#, ParseErrorKind::UnexpectedEnd, (4, 4), "expected '\"' at the end of the string, found the end of the text"),
    (br#""\u12"#, ParseErrorKind::UnexpectedEnd, (5, 5), "expected the rest of an escape, found the end of the text"),
    // A character that the grammar does not allow.
    (b"[,1]", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a value or ']', found ','"),
    (b"[1 2]", ParseErrorKind::UnexpectedCharacter, (3, 4), "expected ',' or ']', found '2'"),
    (b"[1}", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected ',' or ']', found '}'"),
    (b"[1,]", ParseErrorKind::UnexpectedCharacter, (3, 4), "expected a value after ',', found ']'"),
    (b"{a:1}", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a key in double quotes or '}', found 'a'"),
    (br#"{"a" 1}"#, ParseErrorKind::UnexpectedCharacter, (5, 6), "expected ':' after the key, found '1'"),
    (br#"{"a":}"#, ParseErrorKind::UnexpectedCharacter, (5, 6), "expected a value after ':', found '}'"),
    (br#"{"a":1]"#, ParseErrorKind::UnexpectedCharacter, (6, 7), "expected ',' or '}', found ']'"),
    (br#"{"a":1,}"#, ParseErrorKind::UnexpectedCharacter, (7, 8), "expected a key in double quotes after ',', found '}'"),
    (b"1 2", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected the end of the text, found '2'"),
    (b"[1/2]", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected ',' or ']', found '/'"),
    (b"\0", ParseErrorKind::UnexpectedCharacter, (0, 1), "expected a value, found '\\0'"),
    ("[1,\u{e9}]".as_bytes(), ParseErrorKind::UnexpectedCharacter, (3, 5), "found a word, which is no JSON value"),
    ("\u{3002}".as_bytes(), ParseErrorKind::UnexpectedCharacter, (0, 3), "expected a value, found '。'"),
    ("\u{1f600}".as_bytes(), ParseErrorKind::UnexpectedCharacter, (0, 4), "expected a value, found '😀'"),
    // What people write who take JSON for JavaScript, or copy from a text.
    (b"['a']", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a value or ']', found a single quote (a string has straight double quotes)"),
    ("\u{201c}a\u{201d}".as_bytes(), ParseErrorKind::UnexpectedCharacter, (0, 3), "expected a value, found '“' (a string has straight double quotes)"),
    (b"1 // one", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected the end of the text, found '/' (JSON has no comments)"),
    ("\u{feff}1".as_bytes(), ParseErrorKind::UnexpectedCharacter, (0, 3), "expected a value, found a byte order mark"),
    (b"[#1]", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a value or ']', found '#' (JSON has no comments)"),
    (b"[/* 1 */]", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a value or ']', found '/' (JSON has no comments)"),
    // Words.
    (b"None", ParseErrorKind::UnexpectedCharacter, (0, 1), "found the word `None` (in JSON it is null)"),
    (b"nulL", ParseErrorKind::UnexpectedCharacter, (3, 4), "found 'L' in the word `nulL` (in JSON it is null)"),
    (b"{\"a\":True}", ParseErrorKind::UnexpectedCharacter, (5, 6), "found the word `True` (in JSON it is true)"),
    (b"[nan]", ParseErrorKind::UnexpectedCharacter, (2, 3), "found 'a' in the word `nan` (in JSON it is null)"),
    (b"[tru]", ParseErrorKind::UnexpectedCharacter, (4, 5), "found ']' after a word, which is no JSON value"),
    (b"fals3 x", ParseErrorKind::UnexpectedCharacter, (4, 5), "found '3' in a word, which is no JSON value"),
    (b"[word, 1]", ParseErrorKind::UnexpectedCharacter, (1, 2), "found a word, which is no JSON value"),
    (b"foo", ParseErrorKind::UnexpectedCharacter, (1, 2), "found 'o' in a word, which is no JSON value"),
    (b"[Infinity]", ParseErrorKind::UnexpectedCharacter, (1, 2), "found the word `Infinity` (in JSON it is null)"),
    (b"[undefined ]", ParseErrorKind::UnexpectedCharacter, (1, 2), "found the word `undefined` (in JSON it is null)"),
    (b"[_a-b]", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a value or ']', found '_'"),
    // Numbers.
    (b"+1", ParseErrorKind::UnexpectedCharacter, (0, 1), "expected a value, found '+' (a number starts with a digit or a minus)"),
    (b"[1 +2]", ParseErrorKind::UnexpectedCharacter, (3, 4), "expected ',' or ']', found '+'"),
    (b"[.5]", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a value or ']', found '.' (a number starts with a digit or a minus)"),
    (b"[-01]", ParseErrorKind::UnexpectedCharacter, (3, 4), "expected no digit after a leading zero, found '1'"),
    (b"[10 0]", ParseErrorKind::UnexpectedCharacter, (4, 5), "expected ',' or ']', found '0'"),
    (b"-Infinity", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected a digit, found 'I'"),
    (b"1.e5", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected a digit, found 'e'"),
    // Strings.
    (b"\"a\tb\"", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected the escape \\t, found a tab in a string"),
    (b"\"a\nb\"", ParseErrorKind::UnexpectedCharacter, (2, 3), "expected '\"' at the end of the string, found a line break (in a string it is written \\n)"),
    (b"\"ab\r\n", ParseErrorKind::UnexpectedCharacter, (3, 4), "expected '\"' at the end of the string, found a line break (in a string it is written \\n)"),
    (b"\"\x1f\"", ParseErrorKind::UnexpectedCharacter, (1, 2), "expected the escape \\u001f, found the control character itself in a string"),
    (br#""C:\data""#, ParseErrorKind::InvalidEscape, (3, 5), "unknown escape \\d (a backslash itself is written \\\\)"),
    ("\"\\\u{e9}\"".as_bytes(), ParseErrorKind::InvalidEscape, (1, 4), "unknown escape \\é (a backslash itself is written \\\\)"),
    (b"\"\\\n\"", ParseErrorKind::InvalidEscape, (1, 3), "unknown escape \\ followed by a line break (a backslash itself is written \\\\)"),
    (b"\"\\\r\n\"", ParseErrorKind::InvalidEscape, (1, 3), "unknown escape \\ followed by a line break (a backslash itself is written \\\\)"),
    (b"\"\\'\"", ParseErrorKind::InvalidEscape, (1, 3), "unknown escape \\' (a backslash itself is written \\\\)"),
    ("\"\\\u{202e}\"".as_bytes(), ParseErrorKind::InvalidEscape, (1, 5), "unknown escape \\ followed by '\\u{202e}' (a backslash itself is written \\\\)"),
    (br#""\u12G4""#, ParseErrorKind::InvalidEscape, (1, 6), "escape \\u12 needs four hexadecimal digits, found 'G'"),
    ("\"\\u00\u{e9}0\"".as_bytes(), ParseErrorKind::InvalidEscape, (1, 7), "escape \\u00 needs four hexadecimal digits, found 'é'"),
    (br#""\u""#, ParseErrorKind::InvalidEscape, (1, 4), "escape \\u needs four hexadecimal digits, found '\"'"),
    (br#""\uD83D\n""#, ParseErrorKind::LoneSurrogate, (1, 7), "\\uD83D is the first half of a surrogate pair, and the second half does not follow"),
    (br#""\uDBffx""#, ParseErrorKind::LoneSurrogate, (1, 7), "\\uDBff is the first half of a surrogate pair, and the second half does not follow"),
    (br#""\uDBFF""#, ParseErrorKind::LoneSurrogate, (1, 7), "\\uDBFF is the first half of a surrogate pair, and the second half does not follow"),
    (br#""\udc00""#, ParseErrorKind::LoneSurrogate, (1, 7), "\\udc00 is the second half of a surrogate pair, and the first half does not stand before it"),
    (br#""a\udE00""#, ParseErrorKind::LoneSurrogate, (2, 8), "\\udE00 is the second half of a surrogate pair, and the first half does not stand before it"),
    // Bytes.
    (b"\"caf\xe9\"", ParseErrorKind::InvalidUtf8, (4, 5), "expected UTF-8, found the byte 0xE9"),
    (b"\"\xe2\x82\"", ParseErrorKind::InvalidUtf8, (1, 3), "expected UTF-8, found the bytes 0xE2 0x82"),
    (b"[1]\xf0\x9f\x98", ParseErrorKind::InvalidUtf8, (3, 6), "expected UTF-8, found the bytes 0xF0 0x9F 0x98"),
    // What the options refuse.
    (br#"{"a":1,"a":2}"#, ParseErrorKind::DuplicateKey, (7, 10), "duplicate key \"a\""),
    (br#"{"a":1,"\u0061":2}"#, ParseErrorKind::DuplicateKey, (7, 15), "duplicate key \"a\""),
    (b"[[[]]]", ParseErrorKind::DepthLimit, (2, 3), "nesting deeper than 2 levels"),
    (br#"{"a":[{"b":1}]}"#, ParseErrorKind::DepthLimit, (6, 7), "nesting deeper than 2 levels"),
    (br#"[1,2,3,[4],5,6,"a\u00e9"]"#, ParseErrorKind::ValueLimit, (15, 16), "a text with more than 8 values"),
    (br#"{"a":[1,2,3,4,5,6],"b":null}"#, ParseErrorKind::ValueLimit, (23, 24), "a text with more than 8 values"),
];

#[test]
fn every_message_says_what_has_to_be_there_and_what_is() {
    for &(text, kind, (start, end), message) in FAULTS {
        let error = error(text);
        let shown = String::from_utf8_lossy(text);
        assert_eq!((error.kind(), error.location().span().range()), (kind, start..end), "{shown}");
        assert_eq!(format!("{error:#}"), message, "{shown}");
        assert_eq!(error.unexpected().is_some(), kind == ParseErrorKind::UnexpectedCharacter, "{shown}");
        assert_eq!(error.key(), (kind == ParseErrorKind::DuplicateKey).then_some("a"), "{shown}");
        assert_eq!(format!("{error:?}"), format!("{kind:?}({:?})", error.to_string()));
    }
}

/// What stands in front of a fault moves it, and changes neither its kind nor its message.
#[test]
fn a_fault_has_its_line_and_its_column_wherever_it_stands() {
    // The bytes in front of a text, the line on which it starts, and the characters in front of it on that line.
    for (before, line, characters) in [("", 1, 0), (" \t ", 1, 3), ("\n", 2, 0), ("\r\n", 2, 0), ("\r\n\n  ", 3, 2), ("\r", 1, 1)] {
        for &(text, kind, (start, end), message) in FAULTS {
            // A byte order mark is a character like any other behind the first one.
            let moved: Vec<u8> = [before.as_bytes(), text].concat();
            let error = error(&moved);
            let columns = String::from_utf8_lossy(&text[..start]).chars().count();
            let at = error.location();
            assert_eq!(
                (error.kind(), at.span().range(), at.line(), at.column()),
                (kind, before.len() + start..before.len() + end, line, characters + columns + 1),
                "{moved:?}"
            );
            assert_eq!(format!("{error:#}"), message);
            let start = format!("{message} at line {line}, column {}", characters + columns + 1);
            assert!(error.to_string().starts_with(&start), "{error}");
        }
    }
}

/// The same faults behind characters of two, three and four bytes. There a message can name another place in the grammar.
#[test]
fn a_fault_behind_other_characters_has_the_same_kind_and_its_own_location() {
    let before = "[\"\u{e9}\",\r\n \"\u{4e2d}\u{1f600}\", ";
    // An array around a text takes a level and three values from it.
    let is_limit = |kind| matches!(kind, ParseErrorKind::DepthLimit | ParseErrorKind::ValueLimit);
    for &(text, kind, (start, end), _) in FAULTS.iter().filter(|(_, kind, ..)| !is_limit(*kind)) {
        let error = error(&[before.as_bytes(), text].concat());
        let columns = String::from_utf8_lossy(&text[..start]).chars().count();
        let at = error.location();
        assert_eq!(
            (error.kind(), at.span().range(), at.line(), at.column()),
            (kind, before.len() + start..before.len() + end, 2, 8 + columns),
            "{}",
            String::from_utf8_lossy(text)
        );
    }
}

#[test]
fn a_column_counts_characters() {
    for (text, column) in [
        ("[\"é\" x", 6),
        ("[\"中\" x", 6),
        ("[\"😀\" x", 6),
        ("[\"e\u{301}\" x", 7),
        ("[\n\"é\", \"😀\" x", 10),
        ("[\"é", 4),
    ] {
        assert_eq!(error(text.as_bytes()).location().column(), column, "{text}");
    }
}

#[test]
fn a_duplicate_key_names_both_locations() {
    let error = error(b"{\n  \"id\": 1,\r\n  \"\xc3\xa9\": 2, \"id\": 3\n}");
    let first = error.first_key_location().map(|first| (first.line(), first.column(), first.span().range()));
    assert_eq!(first, Some((2, 3, 4..8)));
    assert_eq!((error.location().line(), error.location().column()), (3, 11));
    assert_eq!(error.to_string(), "duplicate key \"id\" at line 3, column 11, first at line 2, column 3");
}

/// What a reader of a file that is cut off wants to know.
#[test]
fn a_text_that_ends_too_early_names_the_container_that_is_open() {
    for (text, message) in [
        ("{\n  \"a\": [[1, 2], \"b", "at line 2, column 19, in an array that starts at line 2, column 8"),
        ("{\n  \"a\": [[1, 2]]", "at line 2, column 16, in an object that starts at line 1, column 1"),
        ("[{}, {\"a\"", "at line 1, column 10, in an object that starts at line 1, column 6"),
        ("[\"\\u12", "at line 1, column 7, in an array that starts at line 1, column 1"),
        ("\"a", "at line 1, column 3"),
    ] {
        for options in [ParseOptions::new(), ParseOptions::new().reject_duplicate_keys()] {
            let error = options.parse_value(text).unwrap_err();
            assert!(error.to_string().ends_with(&format!("found the end of the text {message}")), "{error}");
            assert!(!format!("{error:#}").contains("starts"));
            assert_eq!(options.parse_document(text).err(), Some(error));
        }
    }
}

/// A string without its quotes is a word too, and it can be a secret.
#[test]
fn a_word_is_shown_only_if_it_is_a_literal_of_another_language() {
    for secret in ["hunter2", "nullhunter2", "NaNhunter2", "none_hunter2", "Trué", "nilnil", "trUe1"] {
        let error = error(format!("{{\"a\":{secret}}}").as_bytes());
        for message in [error.to_string(), format!("{error:?}")] {
            assert!(!message.contains(secret) && !message.contains("the word"), "{message}");
        }
    }
    let long = error("a".repeat(1_000).as_bytes());
    assert_eq!(format!("{long:#}"), "found a word, which is no JSON value");
}

#[test]
fn a_long_key_is_cut() {
    let key = "\u{e9}".repeat(1_000);
    let duplicate = error(format!("{{\"{key}\":1,\"{key}\":2}}").as_bytes());
    let start = "\u{e9}".repeat(100);
    assert_eq!(format!("{duplicate:#}"), format!("duplicate key of 2000 bytes, which starts with \"{start}\""));
    assert_eq!(duplicate.key(), Some(&*key));
}

#[test]
fn a_limit_of_one_is_named_in_the_singular() {
    for (levels, message) in [(0, "nesting deeper than 0 levels"), (1, "nesting deeper than 1 level")] {
        let error = ParseOptions::new().max_depth(levels).parse_value("[[]]").unwrap_err();
        assert_eq!((format!("{error:#}").as_str(), error.location().span().start()), (message, levels));
    }
    for (values, message) in [(0, "a text with more than 0 values"), (1, "a text with more than 1 value")] {
        let error = ParseOptions::new().max_values(values).parse_value("[[]]").unwrap_err();
        assert_eq!((format!("{error:#}").as_str(), error.location().span().start()), (message, values));
    }
}

/// Nobody writes a text of four gigabytes for a test.
#[test]
fn a_text_that_is_too_large_says_what_it_is_too_large_for() {
    let error = |kind| ParseError::of_fault(Fault::new(kind, 1), b"[0]", Limits::NONE);
    for (kind, message) in [
        (FaultKind::TooLarge, "a text longer than 4294967295 bytes at line 1, column 2"),
        (FaultKind::NoMemory, "not enough memory for the text at line 1, column 2"),
    ] {
        let error = error(kind);
        assert_eq!((error.kind(), error.location().span().range()), (ParseErrorKind::InputTooLarge, 1..1));
        assert_eq!(error.to_string(), message);
    }
}

/// Two errors are the same when they say the same of the same location.
#[test]
fn an_error_can_be_compared_and_copied() {
    let first = error(b"[1,]");
    assert_eq!(first, first.clone());
    assert_ne!(first, error(b"[1,}"));
    assert_ne!(first, error(b" [1,]"));
    assert_eq!(first.location(), Location::new("[1,]", first.location().span()));
}

#[test]
fn a_redacted_message_says_what_is_wrong_in_words_of_its_own() {
    let strict = ParseOptions::new().reject_duplicate_keys().max_depth(1).max_values(3);
    for (text, message) in [
        (&b"[1,x]"[..], "expected a value after ',', found another character at line 1, column 4"),
        (b"[\"\t\"]", "found a control character in a string at line 1, column 3"),
        (b"[\"\xff\"]", "expected UTF-8, found other bytes at line 1, column 3"),
        (b"[\"\\x\"]", "an escape that JSON does not have at line 1, column 3"),
        (b"[\"\\ud800\"]", "an escape for half of a surrogate pair at line 1, column 3"),
        (br#"{"a":1,"a":2}"#, "duplicate key at line 1, column 8, first at line 1, column 2"),
    ] {
        assert_eq!(strict.parse_document(text).unwrap_err().redacted().to_string(), message);
    }
    // What says nothing of the text stays as it is.
    for text in ["[1", "[[1]]", "[1,2,3]"] {
        let error = strict.parse_document(text).unwrap_err();
        assert_eq!(error.redacted().to_string(), error.to_string());
    }
}
