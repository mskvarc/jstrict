//! The path of a place in a text: where the text is no JSON, and where its values and its keys stand.

use jstrict::{Document, Error, Location, ParseOptions, ShapeError, Value, ValueRef};
use proptest::{prelude::*, sample::Index};

use crate::limits::{change, texts, value};

/// The path of the fault that these options find in `text`, the same through every entry point.
fn path_of_fault(options: &ParseOptions, text: &[u8]) -> String {
    let error = options.parse_document(text).unwrap_err();
    assert_eq!(options.parse_value(text).unwrap_err(), error);
    assert_eq!(options.parse_document_owned(text).unwrap_err(), error);
    let path = error.location().path_in(text);
    assert_eq!(Error::from(error).location().map(|at| at.path_in(text)).as_ref(), Some(&path));
    path
}

#[test]
fn a_fault_has_the_path_of_what_is_not_complete_there() {
    let strict = ParseOptions::new().reject_duplicate_keys().max_depth(4).max_values(9);
    for (text, path) in [
        ("", ""),
        ("x", ""),
        ("1 1", ""),
        ("[1, 2 3]", ""),
        ("[1, [2, x]]", "/1/1"),
        ("[1, [2, ]]", "/1/1"),
        ("[1, [2, }]", "/1/1"),
        ("[1, [2,, 3]]", "/1/1"),
        ("[1, [2, ", "/1/1"),
        ("[1, [2, True]]", "/1/1"),
        ("[1, [2, 'a']]", "/1/1"),
        ("[1, [2, .5]]", "/1/1"),
        ("[1, [x]]", "/1/0"),
        ("[1, [, 2]]", "/1/0"),
        ("[1, [}]", "/1/0"),
        ("[1, [", "/1"),
        ("[1, [ ", "/1"),
        ("[1, [2, 03]]", "/1/1"),
        ("[1, [2, truex]]", "/1/1"),
        ("[1, [2, 3", "/1"),
        ("[1, [2, 3\"a\"]]", "/1"),
        ("[1, [2, 3[]]]", "/1"),
        ("[1, [2, 3:4]]", "/1"),
        ("[1, [2, \"a\"b]]", "/1"),
        ("[1, [2, []b]]", "/1"),
        ("01", ""),
        ("2026-12-26", ""),
        ("{\"a\": 1, \"b\": 01234}", "/b"),
        ("{\"a\": 1, \"b\": 2026-12-26}", "/b"),
        ("{\"a\": 1, \"b\": 1.2.3}", "/b"),
        ("{\"a\": 1, \"b\": 12px}", "/b"),
        ("{\"a\": 1, \"b\": nullable}", "/b"),
        ("{\"a\": 1, \"b\": 2 3}", ""),
        ("{\"a\": 1, \"b\": \"c\"d}", ""),
        ("{\"a\": 1, \"b\": 2\"c\": 3}", ""),
        ("[1, [2, tru]]", "/1/1"),
        ("[1, [fals", "/1/0"),
        ("[1, [2, -]]", "/1/1"),
        ("[1, [2, 2.x]]", "/1/1"),
        ("[1, [2, 2 x]]", "/1"),
        ("tru", ""),
        ("\"a", ""),
        ("{\"a\": 1, \"b\": x}", "/b"),
        ("{\"a\": 1, \"b\": nul}", "/b"),
        ("{\"a\": 1, \"b\" 2}", "/b"),
        ("{\"a\": 1, 2}", ""),
        ("{\"a\": {\"b/~\": [{}, {\"c\": tru}]}}", "/a/b~1~0/1/c"),
        ("{\"a\": [[], [1", "/a/1"),
        ("{\"a\": [\"\\x\"]}", "/a/0"),
        ("{\"a\": [1, \"b\\u12", "/a/1"),
        ("{\"a\": [1, \"b\\ud800\"]}", "/a/1"),
        ("{\"a\": [1, {\"b\\ud800\": 1}]}", "/a/1"),
        ("{\"a\": {\"\\x\": 1}}", "/a"),
        ("{\"a\": \"\\ud800\"}", "/a"),
        ("{\"a\": 1, \"b\": {\"\\u0063\": 1, \"c\": 2}}", "/b/c"),
        ("{\"a\": [[[[]]]]}", "/a/0/0/0"),
        ("[1, [2, 3, 4, 5, 6, 7, {}]]", "/1/6"),
        ("[1, [2, 3, 4, 5, 6, 7, \"\\x\"]]", "/1/6"),
        ("{\"a\": [2, 3, 4, 5, 6, 7, 8], \"\\n\": null}", "/\n"),
    ] {
        assert_eq!(path_of_fault(&strict, text.as_bytes()), path, "{text}");
    }
    for (bytes, path) in [
        (&b"{\"a\": [1, \"\xff\"]}"[..], "/a/1"),
        (b"{\"a\": [1, \"\\u12\xff\"]}", "/a/1"),
        (b"[tru\xff]", "/0"),
        (b"{\"a\": 1, \"\xff\": 1}", ""),
        (b"[[], \xff]", "/1"),
        (b"[[], 1\xff]", "/1"),
        (b"[[] \xff]", ""),
        (b"\xff", ""),
    ] {
        assert_eq!(path_of_fault(&strict, bytes), path, "{}", bytes.escape_ascii());
    }
}

#[test]
fn an_error_about_a_document_leads_to_what_it_is_about() {
    let text = r#"{"list": [{"id": 1}, {"id": "2", "id": 3}, {"n": 300}], "a/b~\u00e9": {"": [true]}}"#;
    let document = Document::parse(text).unwrap();
    let list = document.root().get_required("list").unwrap();
    let item = |place: usize| list.as_array().unwrap().iter().nth(place).unwrap();
    let escaped = document.root().get_required("a/b~é").unwrap().get_required("").unwrap();
    let path = |error: ShapeError| Error::from(error).location().map(|at| at.path_in(document.source()));
    for (error, expected) in [
        (item(0).get_required("name").unwrap_err(), "/list/0"),
        (item(1).get_required("id").unwrap_err(), "/list/1/id"),
        (item(2).read_required::<u8>("n").unwrap_err(), "/list/2/n"),
        (<&str>::try_from(item(2)).unwrap_err(), "/list/2"),
        (bool::try_from(document.root()).unwrap_err(), ""),
        (bool::try_from(escaped).unwrap_err(), "/a~1b~0\u{e9}/"),
        (ShapeError::custom(item(0), "no"), "/list/0"),
    ] {
        assert_eq!(path(error).as_deref(), Some(expected));
    }
}

/// The path that a walk gives the value with this number, and its place.
fn value_with_its_path(document: &Document, number: usize) -> (ValueRef<'_>, String, Location) {
    let mut walk = document.walk();
    let value = walk.nth(number).unwrap();
    (value, walk.path(), value.location().unwrap())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(texts().cases / 4))]

    #[test]
    fn every_place_of_a_text_has_the_path_that_a_walk_has(text in value(), number in any::<Index>()) {
        let document = Document::parse(&text).unwrap();
        let number = number.index(document.walk().count());
        let (value, path, at) = value_with_its_path(&document, number);
        prop_assert_eq!(at.path_in(&text), &*path);
        for member in value.as_object().iter().flat_map(|object| object.members()) {
            let of_value = member.value().location().unwrap().path_in(&text);
            prop_assert_eq!(member.key_location().unwrap().path_in(&text), of_value);
        }

        // A parser that allows only the values in front of it stops at the same place.
        let error = ParseOptions::new().max_values(number).parse_value(&text).unwrap_err();
        prop_assert_eq!(error.location().path_in(&text), &*path);

        // What stands there in place of the value has the path of the value. So has the end of the text, except that an array
        // which ends behind its bracket has no item.
        let front = text.get(..at.span().start()).unwrap();
        let around = path.rsplit_once('/').map_or("", |(around, _)| around);
        let at_the_end = if front.trim_end().ends_with('[') { around } else { &*path };
        for (broken, expected) in [(front.to_owned(), at_the_end), (format!("{front}?"), &path), (format!("{front}\u{e9}"), &path)] {
            let error = Value::parse(&broken).unwrap_err();
            prop_assert_eq!(error.location().path_in(&broken), expected, "{}", broken);
        }
        // One that breaks off behind the first byte is in the value. A digit alone is a whole number.
        let cut = text.get(..=at.span().start()).unwrap();
        if !cut.ends_with(|last: char| last.is_ascii_digit()) {
            let error = Value::parse(cut).unwrap_err();
            prop_assert_eq!(error.location().path_in(cut), &*path);
        }
    }

    #[test]
    fn a_place_of_another_text_has_some_path(text in value(), number in any::<Index>(), other in value(), change in change()) {
        let document = Document::parse(&text).unwrap();
        let (_, _, at) = value_with_its_path(&document, number.index(document.walk().count()));
        let mut other = other.into_bytes();
        if let Some((place, length, piece)) = change {
            let start = other.len() * place / 1000;
            let end = (start + length).min(other.len());
            // What is cut out can be a part of a character.
            other.splice(start..end, piece.bytes().chain([0xc3]));
        }
        let path = at.path_in(&other);
        prop_assert!(path.is_empty() || path.starts_with('/'));
    }
}
