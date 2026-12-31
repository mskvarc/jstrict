//! What an error says besides its words, which are not frozen.

use jstrict::{
    Array,
    ArrayRef,
    Document,
    Error,
    ErrorKind,
    Kind,
    Location,
    Number,
    NumberBuf,
    Object,
    ObjectRef,
    ParseError,
    ParseErrorKind,
    ParseOptions,
    ShapeError,
    ShapeErrorKind,
    Str,
    Value,
    ValueRef,
    canonical,
};
use std::fmt::{Debug, Display};

/// The options that refuse the most.
const STRICT: ParseOptions = ParseOptions::new().max_depth(1).reject_duplicate_keys();

/// The error of a text with these options.
fn error(options: &ParseOptions, text: impl AsRef<[u8]>) -> ParseError {
    options.parse_value(text).unwrap_err()
}

/// The kind of an error and the first and the last offset of its span.
fn fault(error: &ParseError) -> (ParseErrorKind, usize, usize) {
    let span = error.location().span();
    (error.kind(), span.start(), span.end())
}

/// The line and the column of a place.
fn line_and_column(place: Location) -> (usize, usize) {
    (place.line(), place.column())
}

/// The first item of a document that is an array.
fn item(document: &Document) -> ValueRef<'_> {
    document.root().as_array().unwrap().iter().next().unwrap()
}

#[test]
fn the_first_fault_of_a_text_is_the_one_that_counts() {
    for (text, expected) in [
        (b"[1,,\"\\x\",\xff".as_slice(), (ParseErrorKind::UnexpectedCharacter, 3, 4)),
        (b"[\"\\x\",,\xff", (ParseErrorKind::InvalidEscape, 2, 4)),
        (b"[\"\xff\",,\"\\x\"", (ParseErrorKind::InvalidUtf8, 2, 3)),
        (b"[\"\\ud800\",,", (ParseErrorKind::LoneSurrogate, 2, 8)),
        (b"[[1,,", (ParseErrorKind::DepthLimit, 1, 2)),
        (b"[1,,[", (ParseErrorKind::UnexpectedCharacter, 3, 4)),
        (b"{\"a\":1,\"a\":x", (ParseErrorKind::DuplicateKey, 7, 10)),
        (b"{\"a\":x,\"a\":1}", (ParseErrorKind::UnexpectedCharacter, 5, 6)),
        // The digits of an escape come before its meaning.
        (b"\"\\udcxx\"", (ParseErrorKind::InvalidEscape, 1, 6)),
    ] {
        assert_eq!(fault(&error(&STRICT, text)), expected, "{}", text.escape_ascii());
    }
}

#[test]
fn each_fault_has_its_kind_and_its_span() {
    for (kind, faults) in [
        (
            ParseErrorKind::UnexpectedEnd,
            [(b"".as_slice(), 0, 0), (b"[1, 2", 5, 5), (b"\"a", 2, 2), (b"tru", 3, 3), (b"\"\\u12", 5, 5)],
        ),
        (
            ParseErrorKind::UnexpectedCharacter,
            [
                (b"[1, 2}", 5, 6),
                (b"01", 1, 2),
                (b"\xef\xbb\xbf1", 0, 3),
                (b"\"a\tb\"", 2, 3),
                (b"[\xc3\xa9]", 1, 3),
            ],
        ),
        (
            ParseErrorKind::InvalidUtf8,
            [
                (b"\"\xe2\x82\"", 1, 3),
                (b"\"\xc0\x80\"", 1, 2),
                (b"\"\xed\xa0\x80\"", 1, 2),
                (b"\"\xf0\x9f\x98", 1, 4),
                (b"[\xff]", 1, 2),
            ],
        ),
        (
            ParseErrorKind::InvalidEscape,
            [
                (b"\"\\x\"", 1, 3),
                (b"\"\\U0041\"", 1, 3),
                (b"\"\\\xc3\xa9\"", 1, 4),
                (b"\"\\u12g4\"", 1, 6),
                (b"\"\\u123\"", 1, 7),
            ],
        ),
        (
            ParseErrorKind::LoneSurrogate,
            [
                (b"\"\\ud800\"", 1, 7),
                (b"\"a\\udc00\"", 2, 8),
                (b"\"\\ud800\\ud800\\udc00\"", 1, 7),
                (b"\"\\ud800\\n\"", 1, 7),
                (b"\"\\ud800\\u0041\"", 1, 7),
            ],
        ),
        (
            ParseErrorKind::DuplicateKey,
            [
                (b"{\"a\":1,\"a\":2}", 7, 10),
                (b"{\"a\":1,\"\\u0061\":2}", 7, 15),
                (b"{\"a\":1,\"b\":2,\"a\":3}", 13, 16),
                (b"{\"a\":1,\"b\":2,\"b\":3,\"a\":4}", 13, 16),
                (b"{\"\":1, \"\" :2}", 7, 9),
            ],
        ),
        (
            ParseErrorKind::DepthLimit,
            [
                (b"[1,{\"a\":1}]", 3, 4),
                (b"[[]]", 1, 2),
                (b"{\"a\":[1]}", 5, 6),
                (b"{\"a\":{}}", 5, 6),
                (b"[1, 2, [", 7, 8),
            ],
        ),
    ] {
        for (text, start, end) in faults {
            assert_eq!(fault(&error(&STRICT, text)), (kind, start, end), "{}", text.escape_ascii());
        }
    }
}

#[test]
fn a_line_ends_at_a_line_feed_and_a_column_is_a_character() {
    for (before, place) in [
        ("", (1, 1)),
        ("[", (1, 2)),
        // U+00E9, U+1F600 and U+0301 take 2, 4 and 2 bytes, and the last one stands on the letter before it.
        ("[\"\u{e9}\u{1f600}e\u{301}\", ", (1, 10)),
        ("[\r\r\n\t1,\n\n ", (4, 2)),
        ("[\"\u{2028}\u{85}\", \r", (1, 9)),
    ] {
        let at = error(&STRICT, format!("{before}x")).location();
        assert_eq!((line_and_column(at), at.span().start()), (place, before.len()), "{before:?}");
    }
    let document = Document::parse("[\r\n\t\"\u{e9}\"]").unwrap();
    assert_eq!(document.root().location().map(line_and_column), Some((1, 1)));
    assert_eq!(item(&document).location().map(line_and_column), Some((2, 2)));
}

#[test]
fn the_error_about_a_duplicate_key_has_both_places() {
    let error = error(&STRICT, "{\n\"a\": 1,\n  \"a\": 2,\n\"a\": 3}");
    assert_eq!(line_and_column(error.location()), (3, 3));
    assert_eq!(error.first_key_location().map(line_and_column), Some((2, 1)));
}

/// Checks the error of a conversion of the first item of a text into a type.
macro_rules! assert_refused {
    ($text:literal, $kind:ident, $($target:ty)*) => {$(
        let document = Document::parse(concat!("[\n  ", $text, "\n]")).unwrap();
        let error = <$target>::try_from(item(&document)).err().unwrap();
        assert_eq!(error.kind(), ShapeErrorKind::$kind);
        let place = error.location().unwrap();
        assert_eq!((line_and_column(place), place.span().range()), ((2, 3), 4..4 + $text.len()));
    )*};
}

#[test]
fn a_conversion_fails_at_the_value() {
    assert_refused!("null", WrongKind, bool &str String Str &Number NumberBuf ArrayRef<'_> ObjectRef<'_> i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64);
    assert_refused!("[\"7\"]", WrongKind, bool &str &Number ObjectRef<'_> u8 f64);
    assert_refused!("{\"a\":7}", WrongKind, bool &str &Number ArrayRef<'_> u8 f64);
    assert_refused!("\"7\"", WrongKind, bool &Number ArrayRef<'_> ObjectRef<'_> u8 f64);
    assert_refused!("7", WrongKind, bool &str String Str ArrayRef<'_> ObjectRef<'_>);
    assert_refused!("1.5", UnrepresentableNumber, i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);
    assert_refused!("1e400", UnrepresentableNumber, i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64);
    assert_refused!("1e39", UnrepresentableNumber, f32);
}

#[test]
fn an_error_about_a_value_has_no_place() {
    let value = Value::parse("[1,2]").unwrap();
    assert_eq!(bool::try_from(&value).unwrap_err().location(), None);
    assert_eq!(bool::try_from(ValueRef::from(&value)).unwrap_err().location(), None);
    assert_eq!(bool::try_from(value).unwrap_err().location(), None);
    assert_eq!(u8::try_from(Value::from(300)).unwrap_err().location(), None);
    for text in ["1e999", r#"{"a":1,"a":2}"#] {
        let error = canonical::to_string(&Value::parse(text).unwrap()).unwrap_err();
        assert_eq!((error.location(), error.first_key_location()), (None, None));
    }
}

#[test]
fn a_program_makes_an_error_with_words_of_its_own() {
    let document = Document::parse("[\n  0]").unwrap();
    let error = ShapeError::custom(item(&document), "a quantity is at least 1");
    assert_eq!((error.kind(), error.location()), (ShapeErrorKind::Custom, item(&document).location()));
    assert_eq!(format!("{error:#}"), "a quantity is at least 1");
    assert!(error.to_string().starts_with("a quantity is at least 1"));
    let value = Value::from(0);
    let error = ShapeError::custom(&value, format_args!("{value} is too small"));
    assert_eq!((error.location(), error.to_string()), (None, String::from("0 is too small")));
}

#[test]
fn a_program_adds_the_place_that_an_error_does_not_know() {
    let document = Document::parse("[\n  \"1,5\"]").unwrap();
    let string = item(&document).location();
    let error = Error::from("1,5".parse::<NumberBuf>().unwrap_err());
    assert_eq!((error.location(), error.clone().or_at(|| None)), (None, error.clone()));
    let located = error.clone().or_at(|| string);
    assert_eq!((located.kind(), located.location()), (ErrorKind::InvalidNumber, string));
    assert_eq!((located.invalid_number(), format!("{located:#}")), (error.invalid_number(), error.to_string()));
    assert!(located.to_string().starts_with(&error.to_string()) && located.to_string().len() > error.to_string().len());
    // The first place counts, and nobody looks for another one.
    let mut asked = false;
    let kept = located.clone().or_at(|| {
        asked = true;
        document.root().location()
    });
    assert_eq!((kept, asked), (located, false));
}

#[test]
fn an_error_has_what_it_is_about() {
    let unexpected = error(&STRICT, "[1, \u{e9}]");
    assert_eq!((unexpected.unexpected(), unexpected.key()), (Some('\u{e9}'), None));
    let duplicate = error(&STRICT, r#"{"a\n":1,"a\n":2}"#);
    assert_eq!((duplicate.unexpected(), duplicate.key()), (None, Some("a\n")));
    let kinds = bool::try_from(&Value::from("a")).unwrap_err();
    assert_eq!((kinds.expected(), kinds.found()), (Some(Kind::Bool), Some(Kind::String)));
    assert_eq!((kinds.key(), kinds.number()), (None, None));
    let number = u8::try_from(&Value::parse("3.00e2").unwrap()).unwrap_err();
    assert_eq!((number.number().map(Number::as_str), number.expected()), (Some("3.00e2"), None));
    let canonical = canonical::to_string(&Value::parse("[1e999]").unwrap()).unwrap_err();
    assert_eq!((canonical.number().map(Number::as_str), canonical.key()), (Some("1e999"), None));
    let canonical = canonical::to_string(&Value::parse(r#"{"b":1,"b":2}"#).unwrap()).unwrap_err();
    assert_eq!((canonical.number(), canonical.key()), (None, Some("b")));
}

#[test]
fn every_error_turns_into_one_type() {
    let document = Document::parse("[ 1e999 ]").unwrap();
    let parse = error(&STRICT, "[ x ]");
    let shape = u8::try_from(item(&document)).unwrap_err();
    let canonical = canonical::to_string(&document).unwrap_err();
    let number = "x".parse::<NumberBuf>().unwrap_err();
    let float = Value::try_from(f64::NAN).unwrap_err();
    let errors = [
        (Error::from(parse.clone()), ErrorKind::Parse, true),
        (Error::from(shape.clone()), ErrorKind::Shape, true),
        (Error::from(canonical.clone()), ErrorKind::Canonical, true),
        (Error::from(number.clone()), ErrorKind::InvalidNumber, false),
        (Error::from(float), ErrorKind::NonFinite, false),
    ];
    for (error, kind, has_a_place) in &errors {
        assert_eq!(error.kind(), *kind);
        assert_eq!(error.location().map(line_and_column), has_a_place.then_some((1, 3)));
        assert_eq!(error.parse_error(), (*kind == ErrorKind::Parse).then_some(&parse));
        assert_eq!(error.shape_error(), (*kind == ErrorKind::Shape).then_some(&shape));
        assert_eq!(error.canonical_error(), (*kind == ErrorKind::Canonical).then_some(&canonical));
        assert_eq!(error.invalid_number(), (*kind == ErrorKind::InvalidNumber).then_some(&number));
    }
}

#[test]
fn the_alternate_message_leaves_the_place_out() {
    /// Checks the message of an error at line 48 and column 59.
    fn check(error: impl Display + Into<Error>) {
        let (with, without) = (format!("{error}"), format!("{error:#}"));
        assert!(with.contains("48") && with.contains("59"), "{with}");
        assert!(!without.contains("48") && !without.contains("59"), "{without}");
        let error = error.into();
        assert_eq!([format!("{error}"), format!("{error:#}")], [with, without]);
    }

    let before = ["[", &"\n".repeat(47), &" ".repeat(58)].concat();
    check(error(&STRICT, format!("{before}x")));
    let document = Document::parse(format!("{before}1e999]")).unwrap();
    check(bool::try_from(item(&document)).unwrap_err());
    check(u8::try_from(item(&document)).unwrap_err());
    check(canonical::to_string(&document).unwrap_err());
}

#[test]
fn no_message_shows_the_text_of_a_string() {
    /// Checks each text of an error about something that has the word `hunter2` in it.
    fn check(error: impl Display + Debug) {
        for message in [format!("{error}"), format!("{error:#}"), format!("{error:?}"), format!("{error:#?}")] {
            assert!(!message.contains("hunter2"), "{message}");
        }
    }

    for text in [
        b"[\"hunter2".as_slice(),
        b"[\"hunter2\\x\"]",
        b"[\"hunter2\\u12g4\"]",
        b"[\"hunter2\\ud800\"]",
        b"[\"hunter2\t\"]",
        b"[\"hunter2\xff\"]",
        b"[\"hunter2\" 1]",
        b"[\"hunter2\",]",
        b"[\"hunter2\",[]]",
        b"{\"a\":\"hunter2\",\"a\":1}",
        b"{\"a\":\"hunter2\"",
        b"{\"a\":hunter2}",
        b"[truehunter2]",
        b"[null_hunter2]",
        b"[\"a\",nilhunter2",
        b"hunter2",
    ] {
        check(error(&STRICT, text));
    }
    let text = Value::from("hunter2");
    check(bool::try_from(&text).unwrap_err());
    check(u8::try_from(&text).unwrap_err());
    check(f64::try_from(&text).unwrap_err());
    check(NumberBuf::try_from(&text).unwrap_err());
    check(ArrayRef::try_from(&text).unwrap_err());
    check(ObjectRef::try_from(&text).unwrap_err());
    check(Array::try_from(text.clone()).unwrap_err());
    check(Object::try_from(text).unwrap_err());
    check("hunter2".parse::<NumberBuf>().unwrap_err());
    let twice = Document::parse(r#"{"a":"hunter2","a":"hunter2"}"#).unwrap();
    check(canonical::to_string(&twice).unwrap_err());
}

/// A text with a fault, and the path of its place.
type FaultWithPath = (&'static [u8], &'static str);

/// Texts with a fault of each kind, with the limits that the test below has.
const PATHS_OF_FAULTS: [(ParseErrorKind, [FaultWithPath; 5]); 8] = [
    (
        ParseErrorKind::UnexpectedEnd,
        [(b"", ""), (b"[1,", "/1"), (b"[1,{\"a\"", "/1/a"), (b"[1,{\"a\":2", "/1"), (b"[1,[\"a", "/1/0")],
    ),
    (
        ParseErrorKind::UnexpectedCharacter,
        [
            (b"{\"a\":x}", "/a"),
            (b"[1,tru]", "/1"),
            (b"{\"a\" 1}", "/a"),
            (b"{\"a\":1 1}", ""),
            (b"{\"a\":[1,x]}", "/a/1"),
        ],
    ),
    (
        ParseErrorKind::InvalidUtf8,
        [
            (b"\xff", ""),
            (b"[1,\xff]", "/1"),
            (b"{\"a\":\"\xff\"}", "/a"),
            (b"{\"a\":{\"\xff\":1}}", "/a"),
            (b"[1,\"\xff\"]", "/1"),
        ],
    ),
    (
        ParseErrorKind::InvalidEscape,
        [
            (b"\"\\x\"", ""),
            (b"[1,\"\\x\"]", "/1"),
            (b"{\"a\":\"\\x\"}", "/a"),
            (b"{\"\\x\":1}", ""),
            (b"[[],[\"\\x\"]]", "/1/0"),
        ],
    ),
    (
        ParseErrorKind::LoneSurrogate,
        [
            (b"\"\\ud800\"", ""),
            (b"[1,\"\\ud800\"]", "/1"),
            (b"{\"a\":\"\\ud800\"}", "/a"),
            (b"{\"\\ud800\":1}", ""),
            (b"[[],[\"\\ud800\"]]", "/1/0"),
        ],
    ),
    (
        ParseErrorKind::DuplicateKey,
        [
            (b"{\"a\":1,\"a\":2}", "/a"),
            (b"{\"/\":1,\"\\/\":2}", "/~1"),
            (b"[1,{\"a\":1,\"a\":2}]", "/1/a"),
            (b"{\"a\":{\"\":1,\"\":2}}", "/a/"),
            (b"{\"~\":1,\"\\u007e\"", "/~0"),
        ],
    ),
    (
        ParseErrorKind::DepthLimit,
        [
            (b"[[[[]]]]", "/0/0/0"),
            (b"[[1,[[]]]]", "/0/1/0"),
            (b"{\"a\":[{\"b\":{}}]}", "/a/0/b"),
            (b"[[],[[{}]]]", "/1/0/0"),
            (b"[[[{", "/0/0/0"),
        ],
    ),
    (
        ParseErrorKind::ValueLimit,
        [
            (b"[1,2,3,4,5]", "/4"),
            (b"[1,2,3,4,\"a\"]", "/4"),
            (b"[1,2,3,4,null", "/4"),
            (b"[1,2,3,{\"a\":[]}]", "/3/a"),
            (b"[1,2,3,[{}]]", "/3/0"),
        ],
    ),
];

#[test]
fn a_place_has_a_path_in_its_text() {
    // A value has the path that a walk gives it, and a key that of its member.
    let text = r#"[0, {"a": [true, "b"], "~/\u00e9": {"": null}}]"#;
    let document = Document::parse(text).unwrap();
    let mut walk = document.walk();
    while let Some(value) = walk.next() {
        assert_eq!(value.location().unwrap().path_in(text), walk.path());
        for member in value.as_object().iter().flat_map(|object| object.members()) {
            let [key, value] = [member.key_location(), member.value().location()].map(|at| at.unwrap().path_in(text));
            assert_eq!(key, value);
        }
    }
    let document = Document::parse(r#"[{"a": {"b": 1}, "a": {}}]"#).unwrap();
    let missing = item(&document).get_required("b").unwrap_err();
    assert_eq!(missing.location().unwrap().path_in(document.source()), "/0");
    let duplicate = item(&document).get_required("a").unwrap_err();
    assert_eq!(duplicate.location().unwrap().path_in(document.source()), "/0/a");

    for (text, path) in [
        ("[", ""),
        ("[x]", "/0"),
        ("[1,]", "/1"),
        ("[1,True]", "/1"),
        ("[1 2]", ""),
        (r#"{"a":01}"#, "/a"),
        (r#"{"a":[1,2026-12-26]}"#, "/a/1"),
        (r#"{"a":1"b":2}"#, ""),
    ] {
        let error = Value::parse(text).unwrap_err();
        assert_eq!(error.location().path_in(text), path, "{text}");
    }

    let strict = ParseOptions::new().max_depth(3).max_values(5).reject_duplicate_keys();
    for (kind, faults) in PATHS_OF_FAULTS {
        for (text, path) in faults {
            let error = error(&strict, text);
            assert_eq!((error.kind(), &*error.location().path_in(text)), (kind, path), "{}", text.escape_ascii());
        }
    }
}
