//! The text that `canonical::to_string` writes, and what it refuses.

use jstrict::{CanonicalErrorKind, Document, Number, Value, canonical};

/// The canonical form of a text.
fn canonical_text(text: &str) -> String {
    canonical::to_string(&Value::parse(text).unwrap()).unwrap()
}

#[test]
fn members_are_sorted_and_strings_have_the_escapes_of_the_rfc() {
    let text = "{ \"\u{ff5e}\" : [ ] , \"\u{1f600}\" : { } ,\n\"b\" : [ true , null ] , \"a\" : \"\\u002f\\u0022\\u000B\\u000a\u{7f}\u{e9}\" }";
    let expected = "{\"a\":\"/\\\"\\u000b\\n\u{7f}\u{e9}\",\"b\":[true,null],\"\u{1f600}\":{},\"\u{ff5e}\":[]}";
    assert_eq!(canonical_text(text), expected);
}

#[test]
fn a_number_has_the_text_of_the_nearest_double() {
    let text = "[1.50, 1E2, -0, 1e-400, 1e21, 0.0000001, 333333333.33333329, 12345678901234567890]";
    assert_eq!(canonical_text(text), "[1.5,100,0,0,1e+21,1e-7,333333333.3333333,12345678901234567000]");
}

#[test]
fn a_duplicate_key_and_a_number_past_the_range_are_errors_with_their_places() {
    let error = |text: &str| canonical::to_string(&Document::parse(text).unwrap()).unwrap_err();
    let duplicate = error("{\"a\": 1,\n\"a\": 1}");
    assert_eq!((duplicate.kind(), duplicate.key()), (CanonicalErrorKind::DuplicateKey, Some("a")));
    let places = [duplicate.first_key_location(), duplicate.location()].map(|place| place.map(|at| (at.line(), at.column())));
    assert_eq!(places, [Some((1, 2)), Some((2, 1))]);
    let number = error("[1e999]");
    assert_eq!(number.kind(), CanonicalErrorKind::NumberOutOfRange);
    assert_eq!(number.number().map(Number::as_str), Some("1e999"));
    assert_eq!(number.location().map(|at| (at.line(), at.column())), Some((1, 2)));
}
