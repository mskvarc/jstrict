//! Which texts are read, and what is read out of them.

use jstrict::{Document, Location, Object, ObjectRef, ParseError, ParseErrorKind, ParseOptions, Span, Value};
use std::ops::Range;

/// The kind of the error for a text, or `None` if it is read.
fn refused(text: impl AsRef<[u8]>) -> Option<ParseErrorKind> {
    Value::parse(text).err().map(|error| error.kind())
}

/// The string that is the whole of a text.
fn string(text: &str) -> String {
    Value::parse(text).unwrap().as_str().unwrap().to_owned()
}

/// The two objects are the examples of RFC 8259 section 13.
#[test]
fn a_text_of_the_grammar_is_read() {
    for text in [
        "null",
        "true",
        "false",
        "0",
        "-0",
        "-12.50E+07",
        "1e-3",
        "0.00000000000000000000000000000000000000000000000000000000000001",
        "1e999999999999999999999999",
        "\"\"",
        r#""\"\\\/\b\f\n\r\t\u00e9\uD834\uDD1E""#,
        "\"\u{7f}\u{80}\u{2028}\u{ffff}\u{10ffff}\"",
        "[]",
        "{}",
        "{\"\":0}",
        " \t\r\n[ \t\r\n1 \t\r\n, \t\r\n2 \t\r\n] \t\r\n",
        "\n{ \"a\" : 1 , \"b\" : 2 }\n",
        r#"{"Image":{"Width":800,"Height":600,"Title":"View from 15th Floor","Thumbnail":{"Url":"http://www.example.com/image/481989943","Height":125,"Width":100},"Animated":false,"IDs":[116,943,234,38793]}}"#,
        r#"[{"precision":"zip","Latitude":37.7668,"Longitude":-122.3959,"Address":"","City":"SAN FRANCISCO","State":"CA","Zip":"94107","Country":"US"}]"#,
    ] {
        assert_eq!(refused(text), None, "{text}");
    }
}

#[test]
fn a_text_outside_the_grammar_is_an_error() {
    for text in [
        "",
        " ",
        "[1] // one",
        "/* one */ 1",
        "# one\n1",
        "[1,]",
        "[,1]",
        "[1,,2]",
        "{\"a\":1,}",
        "[1 2]",
        "{\"a\" 1}",
        "{\"a\":}",
        "{a:1}",
        "{1:1}",
        "'a'",
        "\"a",
        "\"\\x41\"",
        "\"\\u{41}\"",
        "\"\\u004\"",
        "\"a\tb\"",
        "\"a\nb\"",
        "\"\0\"",
        "01",
        "-01",
        "+1",
        ".5",
        "5.",
        "1.e3",
        "1e",
        "-",
        "- 1",
        "0x1F",
        "1_000",
        "NaN",
        "Infinity",
        "-Infinity",
        "undefined",
        "True",
        "nul",
        "nulll",
        "[1",
        "[1}",
        "]",
        "1 2",
        "[]]",
        "\u{feff}1",
        "\u{a0}1",
        "\u{b}1",
        "1\0",
    ] {
        assert!(refused(text).is_some(), "{text:?}");
    }
}

/// The sequences that RFC 3629 sections 3 and 10 rule out, and one that ends too early.
#[test]
fn bytes_that_are_not_utf8_are_an_error() {
    for bytes in [
        b"\"\xff\"".as_slice(),
        b"\"\x80\"",
        b"\"\xc0\x80\"",
        b"\"\xc1\xbf\"",
        b"\"\xe0\x9f\xbf\"",
        b"\"\xed\xa0\x80\"",
        b"\"\xf4\x90\x80\x80\"",
        b"\"\xf5\x80\x80\x80\"",
        b"\"\xe2\x82\"",
        b"[\xff]",
        b"\xff\xfe1\0",
    ] {
        assert_eq!(refused(bytes), Some(ParseErrorKind::InvalidUtf8), "{bytes:x?}");
    }
}

/// U+1F600 is D83D DE00 in UTF-16.
#[test]
fn the_halves_of_a_surrogate_pair_stand_side_by_side() {
    assert_eq!(string(r#""\ud83d\ude00""#), "\u{1f600}");
    for text in [
        r#""\ud83d""#,
        r#""\ude00""#,
        r#""\ud83d \ude00""#,
        "\"\\ud83d\u{1f600}\"",
        r#""\ud83d\n\ude00""#,
        r#""\ude00\ud83d""#,
        r#""\ud83d\ud83d\ude00""#,
        r#""\ud83d\u0041""#,
        r#"{"\ud83d":1}"#,
    ] {
        assert_eq!(refused(text), Some(ParseErrorKind::LoneSurrogate), "{text}");
    }
}

#[test]
fn every_function_reads_the_same_texts() {
    let options = ParseOptions::new();
    for text in [
        r#"{"a":[1.50,"\u00e9",null]}"#,
        " 7 ",
        "[1,\n2",
        "[1,\n2 3]",
        "[\"\\x\"]",
        "\"\\ud800\"",
        "",
        "[1]]",
    ] {
        let values: [Result<Value, ParseError>; 4] = [Value::parse(text), Value::parse(text.as_bytes()), text.parse(), options.parse_value(text)];
        let documents: [Result<Document, ParseError>; 5] = [
            Document::parse(text),
            Document::parse_owned(text.to_owned()),
            text.parse(),
            options.parse_document(text),
            options.parse_document_owned(text),
        ];
        let documents = documents.map(|document| document.map(|document| Value::from(&document)));
        let expected = Value::parse(text).map(|value| value.to_string());
        for read in values.into_iter().chain(documents) {
            assert_eq!(read.map(|value| value.to_string()), expected, "{text}");
        }
    }
}

/// The escapes of RFC 8259 section 7, and U+00E9 beside its two characters U+0065 U+0301.
#[test]
fn a_string_has_its_characters_and_no_others() {
    assert_eq!(string(r#""\"\\\/\b\f\n\r\t\u0041\u00E9\u00e9\u0000""#), "\"\\/\u{8}\u{c}\n\r\tA\u{e9}\u{e9}\0");
    assert_eq!(string("\"\u{e9}\""), "\u{e9}");
    assert_eq!(string("\"e\u{301}\""), "e\u{301}");
    assert_eq!(string("\"\u{212b}\u{fb01}\""), "\u{212b}\u{fb01}");
}

#[test]
fn max_depth_counts_the_containers_around_each_other() {
    let is_read = |levels: usize, text: &str| match ParseOptions::new().max_depth(levels).parse_value(text) {
        Ok(_) => true,
        Err(error) => {
            assert_eq!(error.kind(), ParseErrorKind::DepthLimit);
            false
        }
    };
    assert_eq!([is_read(0, "7"), is_read(0, "[]"), is_read(0, "{}")], [true, false, false]);
    assert_eq!([is_read(1, "[1]"), is_read(1, "[[]]"), is_read(1, r#"{"a":[]}"#)], [true, false, false]);
    assert_eq!([is_read(2, r#"[[1],{"a":2},[3]]"#), is_read(2, r#"[[1],{"a":[2]}]"#)], [true, false]);
    let levels = 100_000;
    let deep = ["[".repeat(levels), "]".repeat(levels)].concat();
    assert_eq!([is_read(levels, &deep), is_read(levels - 1, &deep)], [true, false]);
    assert!(Value::parse(&deep).is_ok() && Document::parse(&deep).is_ok());
}

#[test]
fn reject_duplicate_keys_looks_at_every_object() {
    let kind = |text: &str| ParseOptions::new().reject_duplicate_keys().parse_value(text).err().map(|error| error.kind());
    for text in [
        r#"{"a":1,"a":1}"#,
        r#"{"a":1,"b":2,"\u0061":3}"#,
        r#"[0,{"b":{"a":1,"a":2}}]"#,
        r#"{"":1,"":2}"#,
    ] {
        assert_eq!(kind(text), Some(ParseErrorKind::DuplicateKey), "{text}");
        assert_eq!(refused(text), None, "{text}");
    }
    for text in [r#"{"a":1,"A":1}"#, r#"{"a":{"a":1},"b":[{"a":1},{"a":1}]}"#, "{\"\u{e9}\":1,\"e\u{301}\":1}"] {
        assert_eq!(kind(text), None, "{text}");
    }
}

#[test]
fn a_document_keeps_its_text_and_a_value_its_part_of_it() {
    let text = "\n{ \"a\" : [ 1.50 , \"\\u0062\" ] , \"c\" : null }\t";
    let document = Document::parse(text).unwrap();
    assert_eq!(document.source(), text);
    assert_eq!(Document::parse_owned(text.to_owned()).unwrap().source(), text);
    assert_eq!(document.root().source(), Some(text.trim()));
    let object = document.root().as_object().unwrap();
    let sources: Vec<_> = object.iter().map(|(_, value)| value.source().unwrap()).collect();
    assert_eq!(sources, ["[ 1.50 , \"\\u0062\" ]", "null"]);
    let (_, items) = object.iter().next().unwrap();
    let sources: Vec<_> = items.as_array().unwrap().iter().map(|item| item.source().unwrap()).collect();
    assert_eq!(sources, ["1.50", "\"\\u0062\""]);
}

#[test]
fn a_value_and_a_key_have_a_place_in_a_document() {
    /// The bytes, the line and the column of a place.
    fn numbers(place: Option<Location>) -> Option<(Range<usize>, usize, usize)> {
        place.map(|at| (at.span().range(), at.line(), at.column()))
    }

    let document = Document::parse("{ \"\u{e9}\" :\n [ 1.0 ] }").unwrap();
    // The key has a character of two bytes between its quotes.
    let member = document.root().as_object().unwrap().members().next().unwrap();
    assert_eq!(numbers(member.key_location()), Some((2..6, 1, 3)));
    assert_eq!(member.key_span().map(Span::range), Some(2..6));
    assert_eq!(member.span().map(Span::range), Some(2..17));
    let item = member.value().as_array().unwrap().iter().next().unwrap();
    for (value, place, source) in [
        (document.root(), (0..19, 1, 1), document.source()),
        (member.value(), (10..17, 2, 2), "[ 1.0 ]"),
        (item, (12..15, 2, 4), "1.0"),
    ] {
        assert_eq!(value.span().map(Span::range), Some(place.0.clone()));
        assert_eq!((numbers(value.location()), value.source()), (Some(place), Some(source)));
    }
    let object = Object::from([("a", 1)]);
    let member = ObjectRef::from(&object).members().next().unwrap();
    assert_eq!((member.span(), member.key_span(), member.key_location()), (None, None, None));
    assert_eq!((member.value().span(), member.value().location(), member.value().source()), (None, None, None));
}

#[test]
fn max_values_counts_every_value_and_no_key() {
    const SIX: ParseOptions = ParseOptions::new().max_values(6);
    let fault = |options: &ParseOptions, text: &str| {
        let error = options.parse_value(text).err()?;
        assert_eq!(options.parse_document(text).err(), Some(error.clone()));
        Some((error.kind(), error.location().span().range()))
    };
    let too_many = |values: usize, text: &str| match fault(&ParseOptions::new().max_values(values), text) {
        Some((kind, place)) => {
            assert_eq!(kind, ParseErrorKind::ValueLimit);
            Some(place)
        }
        None => None,
    };
    let text = r#"[1,[2],{"a":3}]"#;
    assert_eq!(fault(&SIX, text), None);
    assert_eq!(too_many(5, text), Some(12..13));
    // An array, a member and each kind of a scalar.
    let text = r#"[null, true, false, -1.5, "a\n", {"b": []}]"#;
    let places = [0..1, 1..2, 7..8, 13..14, 20..21, 26..27, 33..34, 39..40];
    for (values, place) in places.into_iter().enumerate() {
        assert_eq!(too_many(values, text), Some(place), "{values}");
    }
    assert_eq!(too_many(8, text), None);
    for scalar in ["null", "7", r#" "a" "#] {
        let start = scalar.len() - scalar.trim_start().len();
        assert_eq!((too_many(1, scalar), too_many(0, scalar)), (None, Some(start..start + 1)));
    }
    // The first fault from left to right counts, whether an option or the grammar has it.
    let strict = SIX.max_depth(2).reject_duplicate_keys();
    for (text, kind, start) in [
        ("[1,2,3,4,5,6,x]", ParseErrorKind::ValueLimit, 11),
        ("[1,2,x,4,5,6,7]", ParseErrorKind::UnexpectedCharacter, 5),
        ("[[[]],4,5,6,7]", ParseErrorKind::DepthLimit, 2),
        ("[1,2,3,4,5,[[]]]", ParseErrorKind::ValueLimit, 11),
        (r#"{"a":1,"a":2,"c":3,"d":4,"e":5,"f":6}"#, ParseErrorKind::DuplicateKey, 7),
        (r#"{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"a":7}"#, ParseErrorKind::ValueLimit, 35),
    ] {
        let found = fault(&strict, text).map(|(kind, place)| (kind, place.start));
        assert_eq!(found, Some((kind, start)), "{text}");
    }
}
