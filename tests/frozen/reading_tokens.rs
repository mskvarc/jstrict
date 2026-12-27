//! Reading a text token by token.

use core::ops::Range;
use jstrict::{Document, ParseErrorKind, ParseOptions, RawValue, Reader, Token, Value};
use std::borrow::Cow;

/// Every kind of token, with whitespace, a duplicate key and an escape.
const TEXT: &str = "{ \"a\" : [ 1.50 , \"x\\n\" , true ] ,\n\"\\u0061\":null, \"b\":{} }";

/// What a reader says about its last token.
type Seen = (&'static str, usize, Range<usize>, &'static str);

/// Every token of [`TEXT`] with the depth, the span and the path after it.
const SEEN: [Seen; 13] = [
    ("StartObject", 0, 0..1, ""),
    ("Key(\"a\")", 1, 2..5, "/a"),
    ("StartArray", 1, 8..9, "/a"),
    ("Number(1.50)", 2, 10..14, "/a/0"),
    ("String(\"x\\n\")", 2, 17..22, "/a/1"),
    ("Bool(true)", 2, 25..29, "/a/2"),
    ("EndArray", 1, 30..31, "/a"),
    ("Key(\"a\")", 1, 34..42, "/a"),
    ("Null", 1, 43..47, "/a"),
    ("Key(\"b\")", 1, 49..52, "/b"),
    ("StartObject", 1, 53..54, "/b"),
    ("EndObject", 1, 54..55, "/b"),
    ("EndObject", 0, 56..57, ""),
];

#[test]
fn a_reader_gives_each_token_with_its_depth_its_span_and_its_path() {
    let mut reader = Reader::new(TEXT);
    assert_eq!((reader.depth(), reader.span().range(), reader.path().as_str()), (0, 0..0, ""));
    for (token, depth, span, path) in SEEN {
        assert_eq!(format!("{:?}", reader.next().unwrap().unwrap()), token);
        assert_eq!((reader.depth(), reader.span().range(), reader.path().as_str()), (depth, span, path), "{token}");
        assert_eq!(reader.location().span(), reader.span());
    }
    assert!(reader.next().is_none() && reader.next().is_none());
    assert_eq!((reader.depth(), reader.span().range(), reader.path().as_str()), (0, 56..57, ""));
}

#[test]
fn a_text_that_is_refused_gives_the_error_of_a_parse_once_and_then_nothing() {
    let strict = ParseOptions::new().reject_duplicate_keys().max_depth(3).max_values(6);
    for text in [
        "",
        "[1,]",
        "[1 2]",
        "{\"a\":1",
        "[tru]",
        "[\"\\x\"]",
        "1 2",
        TEXT,
        "[[[[]]]]",
        "[1,2,3,4,5,6]",
        "[1,2,3,4,5,6,",
    ] {
        for options in [ParseOptions::new(), strict.clone()] {
            let expected = options.parse_document(text).err();
            let mut reader = options.reader(text);
            assert_eq!(reader.find_map(Result::err), expected, "{text}");
            assert_eq!(options.reader_from_bytes(text.as_bytes()).find_map(Result::err), expected, "{text}");
            assert!(reader.next().is_none());
            if let Some(error) = expected {
                assert_eq!(reader.read_raw().unwrap_err(), error);
                assert!(reader.next().is_none());
            }
        }
    }
    let bytes = b"[1,\n\"\xff\"]";
    let error = Reader::from_bytes(bytes).find_map(Result::err);
    assert_eq!(error, Document::parse(bytes).err());
    assert_eq!(error.map(|error| error.kind()), Some(ParseErrorKind::InvalidUtf8));
}

#[test]
fn a_raw_value_is_the_one_that_the_last_token_belongs_to() {
    let array = "[ 1.50 , \"x\\n\" , true ]";
    let expected = [TEXT, array, array, "1.50", "\"x\\n\"", "true", array, "null", "null", "{}", "{}", "{}", TEXT];
    let mut reader = Reader::new(TEXT);
    assert_eq!(Reader::new(TEXT).read_raw().map(RawValue::as_str), Ok(TEXT));
    for (number, expected) in expected.into_iter().enumerate() {
        reader.next().unwrap().unwrap();
        let mut other = Reader::new(TEXT);
        assert!(other.by_ref().take(number + 1).all(|token| token.is_ok()));
        assert_eq!(other.read_raw().map(RawValue::as_str), Ok(expected));
        // It has read to the end of the value, and no further.
        assert!(TEXT.get(..other.span().end()).unwrap().ends_with(expected));
        assert_eq!(other.path(), reader.path());
        assert_eq!(other.read_raw().map(RawValue::as_str), Ok(expected));
    }
    assert!(reader.next().is_none());
    assert_eq!(reader.read_raw().map(RawValue::as_str), Ok(TEXT));
}

/// Before the first token, `read_raw` is a check of the whole text.
#[test]
fn a_raw_value_of_the_whole_text_ends_with_the_text() {
    for text in ["[1] x", "1 2", "[1]]", "\"a\"\"", " {} ,"] {
        let mut reader = Reader::new(text);
        assert_eq!(reader.read_raw().unwrap_err(), Document::parse(text).unwrap_err());
        assert!(reader.next().is_none() && reader.read_raw().is_err());
    }
    let mut reader = Reader::new(" [1] ");
    assert_eq!(reader.read_raw().map(RawValue::as_str), Ok("[1]"));
    assert!(reader.next().is_none());
    assert_eq!(reader.read_raw().map(RawValue::as_str), Ok("[1]"));
}

/// The last token, and what the reader says about it before and after the error.
#[test]
fn an_error_leaves_the_reader_at_the_last_token() {
    let strict = ParseOptions::new().reject_duplicate_keys();
    for (text, tokens, path, span) in [
        ("[1,]", 2, "/0", 1..2),
        ("[tru]", 1, "", 0..1),
        ("[", 1, "", 0..1),
        (r#"{"a":1,"b":2,"a":3}"#, 5, "/b", 11..12),
    ] {
        let mut reader = strict.reader(text);
        assert!(reader.by_ref().take(tokens).all(|token| token.is_ok()));
        let depth = path.matches('/').count();
        for _ in 0..2 {
            assert_eq!(
                (reader.path().as_str(), reader.depth(), reader.span().range()),
                (path, depth, span.clone()),
                "{text}"
            );
            assert_eq!(reader.location().span(), reader.span());
            let error = reader.next();
            assert!(error.is_none_or(|token| token.is_err()));
        }
        let error = reader.read_raw().unwrap_err();
        assert_eq!(error, strict.parse_document(text).unwrap_err());
    }
}

#[test]
fn next_and_then_the_raw_value_give_the_items_of_an_array() {
    let mut reader = Reader::new("[ {\"a\":[1]} , 2,\"]\", [ ] ]");
    assert_eq!(reader.next(), Some(Ok(Token::StartArray)));
    let mut items = Vec::new();
    while reader.next().unwrap().unwrap() != Token::EndArray {
        items.push(reader.read_raw().unwrap().as_str());
        assert_eq!(reader.depth(), 1);
    }
    assert_eq!(items, ["{\"a\":[1]}", "2", "\"]\"", "[ ]"]);
    assert!(reader.next().is_none());
}

#[test]
fn what_is_passed_over_is_checked_like_the_rest() {
    let options = ParseOptions::new().reject_duplicate_keys().max_depth(2).max_values(4);
    for (text, kind) in [
        ("[[1 2]]", ParseErrorKind::UnexpectedCharacter),
        ("[{\"a\":1,\"a\":2}]", ParseErrorKind::DuplicateKey),
        ("[[[]]]", ParseErrorKind::DepthLimit),
        ("[[1,2,3]]", ParseErrorKind::ValueLimit),
        ("[[1", ParseErrorKind::UnexpectedEnd),
    ] {
        let mut reader = options.reader(text);
        assert!(reader.next().unwrap().is_ok() && reader.next().unwrap().is_ok());
        let error = reader.read_raw().unwrap_err();
        assert_eq!((error.kind(), Some(&error)), (kind, options.parse_document(text).err().as_ref()));
    }
}

#[test]
fn a_string_and_a_key_outlive_the_reader_and_borrow_unless_they_have_an_escape() {
    let tokens: Vec<_> = Reader::new(TEXT).map(Result::unwrap).collect();
    let is_borrowed = |text: &Cow<'_, str>| matches!(text, Cow::Borrowed(_));
    let texts = tokens.iter().filter_map(|token| match token {
        Token::Key(text) | Token::String(text) => Some((text.as_ref(), is_borrowed(text))),
        Token::Null | Token::Bool(_) | Token::Number(_) | Token::StartArray | Token::EndArray | Token::StartObject | Token::EndObject | _ => None,
    });
    assert!(texts.eq([("a", true), ("x\n", false), ("a", false), ("b", true)]));
    assert_eq!(tokens.len(), SEEN.len());
}

#[test]
fn a_long_text_is_read_like_a_short_one() {
    for length in [0, 50, 100, 1_000, 100_000] {
        let text = format!("[{}{TEXT}]", "[\"\\n\", 1.5], ".repeat(length));
        let value = Value::parse(&text).unwrap();
        let numbers = Reader::new(&text).filter(|token| matches!(token, Ok(Token::Number(_)))).count();
        assert_eq!(numbers, value.walk().filter(|value| value.as_number().is_some()).count());
    }
}
