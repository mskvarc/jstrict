//! The faults that parsers disagree about, and the ones that a text can have in front of others.

use jstrict::{Document, ParseError, ParseErrorKind, Value};

/// The error of a text, the same for a value and a document.
fn error(text: impl AsRef<[u8]>) -> ParseError {
    let text = text.as_ref();
    let error = Value::parse(text).unwrap_err();
    assert_eq!(Some(&error), Document::parse(text).err().as_ref());
    assert_eq!(Some(&error), Document::parse_owned(text).err().as_ref());
    error
}

/// The kind and the first byte of the error of a text.
fn fault(text: impl AsRef<[u8]>) -> (ParseErrorKind, usize) {
    let error = error(text);
    (error.kind(), error.location().span().start())
}

/// RFC 8259 section 7: "its character is encoded as a 12-character sequence, encoding the UTF-16 surrogate pair".
#[test]
fn the_halves_of_a_surrogate_pair_stand_side_by_side() {
    for escape in [r#"\""#, r"\\", r"\/", r"\b", r"\f", r"\n", r"\r", r"\t", "x", " ", r"\u0041", r"\uD800"] {
        let text = format!(r#""\uD83D{escape}\uDE00""#);
        assert_eq!(fault(&text), (ParseErrorKind::LoneSurrogate, 1), "{text}");
    }
    assert_eq!(fault(r#""\uDC00""#), (ParseErrorKind::LoneSurrogate, 1));
    assert_eq!(fault(r#"{"a\uDC00\uD800": 1}"#), (ParseErrorKind::LoneSurrogate, 3));
    let pair = Value::parse(r#""\uD83D\uDE00""#).unwrap();
    assert_eq!(pair.as_str(), Some("\u{1f600}"));
}

/// RFC 8259 section 8.1 allows a parser to ignore the mark or to refuse it.
#[test]
fn a_byte_order_mark_is_refused() {
    let error = error("\u{feff}{}");
    assert_eq!((error.kind(), error.unexpected()), (ParseErrorKind::UnexpectedCharacter, Some('\u{feff}')));
    assert_eq!(error.location().span().range(), 0..3);
}

#[test]
fn an_error_has_the_whole_character() {
    for character in ['\u{e9}', '\u{4e2d}', '\u{1f600}', '\u{10ffff}', '\0', '\u{2028}'] {
        for (text, start) in [(format!("{character}"), 0), (format!("[1,{character}]"), 3), (format!("1{character}"), 1)] {
            let error = error(&text);
            assert_eq!(error.unexpected(), Some(character), "{text}");
            assert_eq!(error.location().span().range(), start..start + character.len_utf8(), "{text}");
        }
        let error = error(format!(r#""\{character}""#));
        assert_eq!((error.kind(), error.unexpected()), (ParseErrorKind::InvalidEscape, None));
        assert_eq!(error.location().span().range(), 1..2 + character.len_utf8());
    }
}

/// The bytes that form no character are the longest start of one, as in Unicode 16 section 3.9, table 3-8.
#[test]
fn bytes_that_are_not_utf_8_are_a_fault_as_far_as_they_belong_together() {
    for (bytes, length) in [
        (&b"\x80"[..], 1),
        (b"\xc0\xaf", 1),
        (b"\xe0\x9f\xbf", 1),
        (b"\xed\xa0\x80", 1),
        (b"\xe2\x82", 2),
        (b"\xf4\x90\x80\x80", 1),
        (b"\xf0\x9f\x98", 3),
        (b"\xc3\"", 1),
    ] {
        for before in ["", "[1, ", "\"\u{e9}", "{\"a"] {
            let error = error([before.as_bytes(), bytes].concat());
            assert_eq!(error.kind(), ParseErrorKind::InvalidUtf8, "{bytes:x?}");
            assert_eq!(error.location().span().range(), before.len()..before.len() + length, "{bytes:x?}");
        }
    }
}

#[test]
fn of_two_faults_the_first_one_is_reported() {
    for (text, first) in [
        (&b"[1,] \xff"[..], (ParseErrorKind::UnexpectedCharacter, 3)),
        (b"[\"\xff\",]", (ParseErrorKind::InvalidUtf8, 2)),
        (br#"["\x", "\uD800"]"#, (ParseErrorKind::InvalidEscape, 2)),
        (br#""\uDCxx""#, (ParseErrorKind::InvalidEscape, 1)),
        (b"\"\\uD800\xff", (ParseErrorKind::InvalidUtf8, 7)),
        (b"\"\xf0\x9f", (ParseErrorKind::InvalidUtf8, 1)),
    ] {
        assert_eq!(fault(text), first, "{}", String::from_utf8_lossy(text));
    }
}

/// `parse` of the standard library goes the same way.
#[test]
fn a_str_parses_into_a_value_and_a_document() {
    assert_eq!("[1".parse::<Value>().unwrap_err(), error("[1"));
    assert_eq!("[1".parse::<Document>().map(|_| ()), Err(error("[1")));
    assert_eq!("7".parse::<Document>().map(|document| document.source() == "7"), Ok(true));
}
