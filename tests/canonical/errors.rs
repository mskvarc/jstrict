//! The values that RFC 8785 has no text for.

use jstrict::{CanonicalError, CanonicalErrorKind, Document, Location, Number, Value, canonical};

use crate::canonical_text;

/// The line and the column of a place.
fn place(location: Option<Location>) -> Option<(usize, usize)> {
    location.map(|at| (at.line(), at.column()))
}

/// The error for the document of a text.
fn error(text: &str) -> CanonicalError {
    canonical::to_string(&Document::parse(text).unwrap()).unwrap_err()
}

/// Section 3.1: "JSON objects MUST NOT exhibit duplicate property names."
#[test]
fn a_duplicate_key_is_an_error_with_both_places() {
    let error = error("[{\n  \"b\": 1,\n  \"a\": [],\n  \"c\": 0,\n  \"\\u0061\": [], \"b\": 1\n}]");
    assert_eq!((error.kind(), error.key()), (CanonicalErrorKind::DuplicateKey, Some("a")));
    assert_eq!((place(error.first_key_location()), place(error.location())), (Some((3, 3)), Some((5, 3))));
    assert!(error.number().is_none());
}

/// Section 3.2.2.3: "occurrences of NaN or Infinity MUST cause a compliant JCS implementation to terminate with an
/// appropriate error", and the double nearest to these numbers is infinite.
#[test]
fn a_number_past_the_range_of_a_double_is_an_error_with_its_place() {
    let error = error("{\"a\":\n [1, -1.0e400]}");
    assert_eq!(error.kind(), CanonicalErrorKind::NumberOutOfRange);
    assert_eq!(error.number().map(Number::as_str), Some("-1.0e400"));
    assert_eq!((place(error.location()), error.first_key_location()), (Some((2, 6)), None));
    assert!(error.key().is_none());
    assert_eq!(canonical_text("1.7976931348623157e308").unwrap(), "1.7976931348623157e+308");
    // Halfway between the largest double and the next power of two, a tie goes to infinity.
    let tie = "179769313486231580793728971405303415079934132710037826936173778980444968292764750946649017977587207096330286416692887910946555547851940402630657488671505820681908902000708383676273854845817711531764475730270069855571366959622842914819860834936475292719074168444365510704342711559699508093042880177904174497792";
    assert_eq!(canonical_text(tie), Err(CanonicalErrorKind::NumberOutOfRange));
}

#[test]
fn an_error_is_found_on_every_level_and_a_value_has_no_places() {
    for (text, kind) in [
        ("1e400", CanonicalErrorKind::NumberOutOfRange),
        (r#"{"a":1,"a":1}"#, CanonicalErrorKind::DuplicateKey),
        (r#"{"b":[{"a":{"":0,"":0}}]}"#, CanonicalErrorKind::DuplicateKey),
        (r#"{"b":[[{"a":1e309}]]}"#, CanonicalErrorKind::NumberOutOfRange),
    ] {
        assert_eq!(canonical_text(text), Err(kind), "{text}");
        let error = canonical::to_string(&Value::parse(text).unwrap()).unwrap_err();
        assert_eq!((error.location(), error.first_key_location()), (None, None), "{text}");
    }
    // The same key in two objects is no duplicate.
    assert_eq!(canonical_text(r#"{"a":{"a":1},"b":[{"a":1}]}"#).unwrap(), r#"{"a":{"a":1},"b":[{"a":1}]}"#);
}
