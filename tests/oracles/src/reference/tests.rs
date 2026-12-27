//! The faults and the places that the reference has to find, by hand.

use super::{Fault, FaultKind, Limits, path_of_fault, read, read_within};
use crate::event::{Event, Number};

/// Texts with their first fault.
const FAULTS: [(&[u8], FaultKind, usize); 48] = [
    (b"", FaultKind::UnexpectedEnd, 0),
    (b" \n", FaultKind::UnexpectedEnd, 2),
    (b"nul", FaultKind::UnexpectedEnd, 3),
    (b"nulL", FaultKind::Unexpected, 3),
    (b"True", FaultKind::Unexpected, 0),
    (b"nullx", FaultKind::Unexpected, 4),
    (b"1 1", FaultKind::Unexpected, 2),
    (b"\x0b1", FaultKind::Unexpected, 0),
    ("\u{feff}1".as_bytes(), FaultKind::Unexpected, 0),
    ("[1,\u{e9}]".as_bytes(), FaultKind::Unexpected, 3),
    (b"[", FaultKind::UnexpectedEnd, 1),
    (b"[1", FaultKind::UnexpectedEnd, 2),
    (b"[1,", FaultKind::UnexpectedEnd, 3),
    (b"[1,]", FaultKind::Unexpected, 3),
    (b"[,1]", FaultKind::Unexpected, 1),
    (b"[1 2]", FaultKind::Unexpected, 3),
    (b"[1}", FaultKind::Unexpected, 2),
    (b"]", FaultKind::Unexpected, 0),
    (b"{", FaultKind::UnexpectedEnd, 1),
    (b"{1:1}", FaultKind::Unexpected, 1),
    (br#"{"a"}"#, FaultKind::Unexpected, 4),
    (br#"{"a" 1}"#, FaultKind::Unexpected, 5),
    (br#"{"a":}"#, FaultKind::Unexpected, 5),
    (br#"{"a":1,}"#, FaultKind::Unexpected, 7),
    (br#"{"a":1]"#, FaultKind::Unexpected, 6),
    (b"01", FaultKind::Unexpected, 1),
    (b"-", FaultKind::UnexpectedEnd, 1),
    (b"-a", FaultKind::Unexpected, 1),
    (b"+1", FaultKind::Unexpected, 0),
    (b".1", FaultKind::Unexpected, 0),
    (b"1.", FaultKind::UnexpectedEnd, 2),
    (b"1.e1", FaultKind::Unexpected, 2),
    (b"1e+", FaultKind::UnexpectedEnd, 3),
    (b"1e+-1", FaultKind::Unexpected, 3),
    (br#""a"#, FaultKind::UnexpectedEnd, 2),
    (b"\"a\tb\"", FaultKind::Unexpected, 2),
    (br#""\"#, FaultKind::UnexpectedEnd, 2),
    (br#""a\x""#, FaultKind::InvalidEscape, 2),
    (br#""\u12G4""#, FaultKind::InvalidEscape, 1),
    (br#""\u12"#, FaultKind::UnexpectedEnd, 5),
    (br#""\uD800x""#, FaultKind::LoneSurrogate, 1),
    (br#""\uD800\uD800\uDC00""#, FaultKind::LoneSurrogate, 1),
    (br#""\uD800\uDC0x""#, FaultKind::LoneSurrogate, 1),
    (br#""a\uDFFF""#, FaultKind::LoneSurrogate, 2),
    (br#""\uDBFF"#, FaultKind::UnexpectedEnd, 7),
    (br#""\uDBFF\uDF"#, FaultKind::UnexpectedEnd, 11),
    (br#""\uD800\u1"#, FaultKind::UnexpectedEnd, 10),
    (br#""\uDCxx""#, FaultKind::InvalidEscape, 1),
];

/// Texts with bytes that are not UTF-8, with their first fault.
const INVALID_BYTES: [(&[u8], FaultKind, usize); 10] = [
    (b"\xff", FaultKind::InvalidUtf8, 0),
    (b"1\xff", FaultKind::InvalidUtf8, 1),
    (b"\"a\xc3\"", FaultKind::InvalidUtf8, 2),
    (b"\"\xc3", FaultKind::InvalidUtf8, 1),
    (b"\"\xed\xa0\x80\"", FaultKind::InvalidUtf8, 1),
    (b"\"\\\xff", FaultKind::InvalidUtf8, 2),
    (b"\"\\uD800\xff", FaultKind::InvalidUtf8, 7),
    (b"\"\\u12\xff", FaultKind::InvalidUtf8, 5),
    (b"[x\xff", FaultKind::Unexpected, 1),
    (b"\"\\x\xff", FaultKind::InvalidEscape, 1),
];

#[test]
fn the_first_fault_is_found_at_its_place() {
    for (text, kind, offset) in FAULTS.into_iter().chain(INVALID_BYTES) {
        assert_eq!(read(text), Err(Fault { kind, offset }), "{:?}", String::from_utf8_lossy(text));
    }
}

#[test]
fn a_value_is_read_in_the_order_of_the_text() {
    let reading = read(br#" { "a" : [ -0.50E+1 , true ] , "\u00e9\n" : { } , "a" : null } "#).unwrap();
    let events = [
        Event::StartObject,
        Event::Key("a".to_owned()),
        Event::StartArray,
        Event::Number(Number::Text("-0.50E+1".to_owned())),
        Event::Bool(true),
        Event::EndArray,
        Event::Key("\u{e9}\n".to_owned()),
        Event::StartObject,
        Event::EndObject,
        Event::Key("a".to_owned()),
        Event::Null,
        Event::EndObject,
    ];
    assert_eq!(reading.events, events);
    assert_eq!(reading.spans.unwrap(), [1..62, 3..6, 9..28, 11..19, 22..26, 31..41, 44..47, 50..53, 56..60]);
}

#[test]
fn every_escape_is_decoded() {
    let reading = read(br#""\"\\\/\b\f\n\r\t\u0041\u20aC\uD834\udd1E""#).unwrap();
    assert_eq!(reading.events, [Event::String("\"\\/\u{8}\u{c}\n\r\tA\u{20ac}\u{1d11e}".to_owned())]);
}

#[test]
fn deep_nesting_is_read_without_an_overflow() {
    let levels = 200_000;
    let reading = read((r#"[{"":"#.repeat(levels) + "1" + &"}]".repeat(levels)).as_bytes()).unwrap();
    assert_eq!(reading.events.len(), 5 * levels + 1);
}

/// Texts with the path of their first fault, by hand from the rule of `Location::path_in`.
const PATHS: [(&[u8], &str); 58] = [
    // The whole text has the empty path.
    (b"", ""),
    (b" x", ""),
    (b"01", ""),
    (b"1 1", ""),
    (b"[] x", ""),
    (b"\xff", ""),
    // The first item starts with anything but the bracket at the end.
    (b"[", ""),
    (b"[ ", ""),
    (b"[x", "/0"),
    (b"[}", "/0"),
    (b"[,", "/0"),
    (b"[:", "/0"),
    (b"[\xff", "/0"),
    (b"[]]", ""),
    // The others start with their comma.
    (b"[1,", "/1"),
    (b"[1, ", "/1"),
    (b"[1,]", "/1"),
    (b"[1,,", "/1"),
    (b"[1,2,x", "/2"),
    (b"[1,\xff", "/1"),
    // Between two items the array is the innermost value.
    (b"[1", ""),
    (b"[1 ", ""),
    (b"[1 2", ""),
    (b"[1}", ""),
    (b"[1:", ""),
    (b"[1\"", ""),
    (b"[1[", ""),
    (b"[1{", ""),
    (b"[\"\"x", ""),
    (b"[[]x", ""),
    (b"[{}x", ""),
    (b"[1 \xff", ""),
    // What stands directly behind a number or a literal name belongs to it.
    (b"[1x", "/0"),
    (b"[01", "/0"),
    (b"[1.2.", "/0"),
    (b"[1/", "/0"),
    (b"[1\x0b", "/0"),
    (b"[1\xff", "/0"),
    (b"[nullx", "/0"),
    (b"[true1", "/0"),
    ("[false\u{a0}".as_bytes(), "/0"),
    (b"[0,-", "/1"),
    (b"[0,tru", "/1"),
    // A member starts when its key is complete.
    (b"{", ""),
    (b"{x", ""),
    (b"{\"a", ""),
    (b"{\"\\x", ""),
    (b"{\"a\"", "/a"),
    (b"{\"a\"}", "/a"),
    (b"{\"a\":", "/a"),
    (b"{\"a\":}", "/a"),
    (b"{\"a\":1", ""),
    (b"{\"a\":1,", ""),
    (b"{\"a\":1,}", ""),
    (b"{\"a\":1x", "/a"),
    // The steps are those of RFC 6901 section 3.
    (br#"{"/~1":[{"":x"#, "/~1~01/0/"),
    (br#"{"\u007e\u002F\"":x"#, "/~0~1\""),
    (br#"[[],[0,{"a":{"b":[[[0,1]"#, "/1/1/a/b/0"),
];

#[test]
fn a_fault_has_the_path_of_what_it_is_in() {
    for (text, path) in PATHS {
        assert_eq!(
            path_of_fault(text, Limits::default()).as_deref(),
            Some(path),
            "{:?}",
            String::from_utf8_lossy(text)
        );
    }
    assert_eq!(path_of_fault(b"[1]", Limits::default()), None);
}

/// A limit is passed by a value, and a key is there twice in a member, so these faults have the path of that part.
#[test]
fn a_fault_of_a_limit_has_the_path_of_what_is_too_much() {
    let levels = Limits {
        levels: Some(2),
        ..Limits::default()
    };
    let values = Limits {
        values: Some(3),
        ..Limits::default()
    };
    let unique_keys = Limits {
        unique_keys: true,
        ..Limits::default()
    };
    for (limits, text, kind, offset, path) in [
        (levels, r#"{"a":[0,[]]}"#, FaultKind::DepthLimit, 8, "/a/1"),
        (levels, r#"[{"a":{}}]"#, FaultKind::DepthLimit, 6, "/0/a"),
        (values, "[1,2,3]", FaultKind::ValueLimit, 5, "/2"),
        (values, r#"{"a":{"b":0,"c":0}}"#, FaultKind::ValueLimit, 16, "/a/c"),
        (unique_keys, r#"[{"a":1,"\u0061":2}]"#, FaultKind::DuplicateKey { first: Some(2) }, 8, "/0/a"),
        (unique_keys, r#"{"a":{"b":1,"b"#, FaultKind::UnexpectedEnd, 14, "/a"),
    ] {
        assert_eq!(read_within(text.as_bytes(), limits), Err(Fault { kind, offset }), "{text}");
        assert_eq!(path_of_fault(text.as_bytes(), limits).as_deref(), Some(path), "{text}");
    }
}
