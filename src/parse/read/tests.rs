//! The check of the encoding and of the length, and which of two faults comes first.

use crate::parse::{
    ParseErrorKind,
    limits::{DuplicateKeys, Limits},
    padded::{PADDING, StackRoom},
    read::{check_value, check_value_in_bytes, check_value_owned, read_document, read_document_owned, read_value},
};
use alloc::string::String;

/// The kind and the offset of the error, the same for a document with a copy of the text, for one with its buffer, and for a
/// value.
fn fault(bytes: &[u8], limits: Limits) -> Option<(ParseErrorKind, usize)> {
    let error = read_document(bytes, limits).err();
    assert_eq!(error, read_document_owned(bytes.into(), limits).err());
    assert_eq!(error, read_value(bytes, limits).err());
    error.map(|error| (error.kind(), error.location().span().start()))
}

#[test]
fn the_text_comes_back_as_it_was() {
    let text = "[1, \"\u{e9}\u{1f600}\\n\"] \n";
    for answer in [read_document(text.as_bytes(), Limits::NONE), read_document_owned(text.into(), Limits::NONE)] {
        assert_eq!(answer.map(|document| String::from(document.source())), Ok(String::from(text)));
    }
}

/// Texts around the length from which on the check leaves the stack.
#[test]
fn a_check_has_the_faults_of_a_value_and_no_whitespace() {
    let lengths = [1, StackRoom::LONGEST - 1, StackRoom::LONGEST, StackRoom::LONGEST + 1, 5_000];
    for length in lengths.into_iter().take(if cfg!(miri) { 4 } else { 5 }) {
        let value = "7".repeat(length);
        for text in [value.clone(), [" \n", &value].concat(), [&value, "\r\t "].concat(), [" ", &value, " "].concat()] {
            assert_eq!(
                (check_value(&text), check_value_in_bytes(text.as_bytes())),
                (Ok(value.as_str()), Ok(value.as_str()))
            );
            assert_eq!(check_value_owned(text), Ok(value.clone()));
        }
        for wrong in ["[", " 1", "x", "\u{e9}"].map(|end| [value.as_str(), end].concat()) {
            let error = read_value(wrong.as_bytes(), Limits::NONE).err();
            assert!(error.is_some());
            assert_eq!(
                (check_value(&wrong).err(), check_value_in_bytes(wrong.as_bytes()).err()),
                (error.clone(), error.clone())
            );
            assert_eq!(check_value_owned(wrong).err(), error);
        }
    }
}

#[test]
fn a_text_with_room_to_spare_is_checked_where_it_is() {
    for length in [0, StackRoom::LONGEST, 100_000] {
        let mut text = String::with_capacity(length + 2 + PADDING);
        text.push('[');
        text.extend((0..length).map(|_| ' '));
        text.push(']');
        let place = text.as_ptr();
        assert_eq!(check_value_owned(text).map(|text| (text.as_ptr(), text.len())), Ok((place, length + 2)));
    }
}

#[test]
fn a_byte_that_is_not_utf_8_is_a_fault_where_it_stands() {
    for (bytes, kind, offset) in [
        (&b"\xff"[..], ParseErrorKind::InvalidUtf8, 0),
        (b"1\xff", ParseErrorKind::InvalidUtf8, 1),
        (b"[1]\xff", ParseErrorKind::InvalidUtf8, 3),
        (b"\"a\xc3\"", ParseErrorKind::InvalidUtf8, 2),
        (b"\"\xc3", ParseErrorKind::InvalidUtf8, 1),
        (b"\"\xed\xa0\x80\"", ParseErrorKind::InvalidUtf8, 1),
        (b"\"\\\xff", ParseErrorKind::InvalidUtf8, 2),
        (b"\"\\uD800\xff", ParseErrorKind::InvalidUtf8, 7),
        (b"tru\xff", ParseErrorKind::InvalidUtf8, 3),
        // What comes first is reported, whatever stands behind it.
        (b"[x\xff", ParseErrorKind::UnexpectedCharacter, 1),
        (b"\"\\x\xff", ParseErrorKind::InvalidEscape, 1),
        (b"\"\\uDC00\xff", ParseErrorKind::LoneSurrogate, 1),
        (b"1 1 \xff", ParseErrorKind::UnexpectedCharacter, 2),
    ] {
        assert_eq!(fault(bytes, Limits::NONE), Some((kind, offset)), "{bytes:x?}");
        assert_eq!(check_value_in_bytes(bytes).err(), read_value(bytes, Limits::NONE).err(), "{bytes:x?}");
    }
}

#[test]
fn a_text_past_the_limit_is_refused_at_the_limit() {
    let fault = |longest, bytes: &[u8]| fault(bytes, Limits { longest, ..Limits::NONE });
    let too_large = |offset| Some((ParseErrorKind::InputTooLarge, offset));
    assert_eq!(fault(5, b"[1,2]"), None);
    assert_eq!(fault(4, b"[1,2]"), too_large(4));
    assert_eq!(fault(5, b"[1,2] "), too_large(5));
    assert_eq!(fault(0, b"1"), too_large(0));
    // A character that crosses the limit begins in front of it.
    assert_eq!(fault(3, "\"a\u{1f600}\"".as_bytes()), too_large(2));
    // A fault that comes before the limit is reported, and one behind it is not.
    assert_eq!(fault(4, b"[1 2]"), Some((ParseErrorKind::UnexpectedCharacter, 3)));
    assert_eq!(fault(3, b"[1,2 3]"), too_large(3));
    assert_eq!(fault(3, b"[1,2\xff"), too_large(3));
    assert_eq!(fault(4, b"[1,2\xff"), Some((ParseErrorKind::InvalidUtf8, 4)));
}

/// A duplicate key is a fault from its second quotation mark on, before anything that stands behind that.
#[test]
fn the_faults_of_the_options_take_their_place_in_the_order_of_the_text() {
    let limits = Limits {
        longest: 24,
        max_depth: Some(2),
        duplicate_keys: DuplicateKeys::Reject,
        ..Limits::NONE
    };
    for (bytes, kind, offset) in [
        (&br#"{"a":1,"a""#[..], ParseErrorKind::DuplicateKey, 7),
        (br#"{"a":1,"a" 2}"#, ParseErrorKind::DuplicateKey, 7),
        (br#"{"a":1,"a":x}"#, ParseErrorKind::DuplicateKey, 7),
        (br#"{"a":1,"a":[[]]}"#, ParseErrorKind::DuplicateKey, 7),
        (b"{\"a\":1,\"a\":\"\xff\"}", ParseErrorKind::DuplicateKey, 7),
        (br#"{"a":1,"a":2}            "#, ParseErrorKind::DuplicateKey, 7),
        (br#"{"a":[],"a":{"b":1,"b":2"#, ParseErrorKind::DuplicateKey, 8),
        (br#"{"a":{"b":1,"b":2},"a":0"#, ParseErrorKind::DuplicateKey, 12),
        (br#"[{"b":1,"b":2},x"#, ParseErrorKind::DuplicateKey, 8),
        // The key is not complete, so nobody knows it.
        (br#"{"a":1,"a"#, ParseErrorKind::UnexpectedEnd, 9),
        (br#"{"a":1,"a\x":1}"#, ParseErrorKind::InvalidEscape, 9),
        (br#"{"a":1,"b":[[],"a":1}"#, ParseErrorKind::DepthLimit, 12),
        (br#"{"a":1 "a":1}"#, ParseErrorKind::UnexpectedCharacter, 7),
    ] {
        assert_eq!(fault(bytes, limits), Some((kind, offset)), "{}", String::from_utf8_lossy(bytes));
    }
}

/// A value past the limit is a fault from its first byte on, before anything that is wrong inside of it.
#[test]
fn a_value_past_the_limit_takes_its_place_in_the_order_of_the_text() {
    let limits = Limits {
        max_depth: Some(2),
        max_values: Some(3),
        duplicate_keys: DuplicateKeys::Reject,
        ..Limits::NONE
    };
    for (bytes, kind, offset) in [
        (&b"[1,2,3]"[..], ParseErrorKind::ValueLimit, 5),
        (br#"[1,2,"\x"]"#, ParseErrorKind::ValueLimit, 5),
        (br#"[1,2,"a"#, ParseErrorKind::ValueLimit, 5),
        (b"[1,2,tru]", ParseErrorKind::ValueLimit, 5),
        (b"[1,2,-]", ParseErrorKind::ValueLimit, 5),
        (b"[1,2,\"\xff\"]", ParseErrorKind::ValueLimit, 5),
        (b"[1,2,3,\xff]", ParseErrorKind::ValueLimit, 5),
        (br#"{"a":1,"b":2,"b":3}"#, ParseErrorKind::DuplicateKey, 13),
        (br#"{"a":1,"b":2,"c":3,"c":4}"#, ParseErrorKind::ValueLimit, 17),
        (b"[1,[[]]]", ParseErrorKind::ValueLimit, 4),
        // What stands in front of the value is reported, and what cannot start one is no value.
        (b"[1 2,3]", ParseErrorKind::UnexpectedCharacter, 3),
        (b"[1,2,x]", ParseErrorKind::UnexpectedCharacter, 5),
        (b"[1,2,", ParseErrorKind::UnexpectedEnd, 5),
        (br#"["\x",2,3]"#, ParseErrorKind::InvalidEscape, 2),
        (b"[1,2,\xff]", ParseErrorKind::InvalidUtf8, 5),
        (b"[[[]]]", ParseErrorKind::DepthLimit, 2),
    ] {
        assert_eq!(fault(bytes, limits), Some((kind, offset)), "{}", String::from_utf8_lossy(bytes));
    }
    assert_eq!(fault(br#" {"a":[1]} "#, limits), None);
}

/// The same key is no duplicate in another object, and as a value.
#[test]
fn keys_of_other_objects_are_no_duplicates() {
    let limits = Limits {
        duplicate_keys: DuplicateKeys::Reject,
        ..Limits::NONE
    };
    let text = br#"{"a":{"a":["a",{"a":1},{"a":1}]},"b":{"a":{"b":"a"}},"":"a","A":1}"#;
    assert_eq!(fault(text, limits), None);
}
