//! Pairs of values, by the words of RFC 6902 section 4.6.

use super::equal_texts;

/// Whether two texts hold equal values.
fn are_equal(left: &str, right: &str) -> bool {
    equal_texts(left.as_bytes(), right.as_bytes()).unwrap()
}

#[test]
fn values_of_different_text_can_be_equal() {
    let pairs = [
        ("1", "1.0"),
        ("1", "10e-1"),
        ("100", "1E+2"),
        ("0.0120", "12e-3"),
        ("-0.0", "0e99"),
        ("1e99999999999999999999999999999999999999999", "10e99999999999999999999999999999999999999998"),
        (r#""\u0061/""#, r#""a\/""#),
        (r#"{"a":1,"b":[2]}"#, r#"{ "b" : [2.0], "a" : 1 }"#),
        (r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#),
        (r#"[{"a":{"b":1,"b":2}}]"#, r#"[{"a":{"b":2,"b":1}}]"#),
    ];
    for (left, right) in pairs {
        assert!(are_equal(left, right) && are_equal(right, left), "{left} and {right}");
    }
}

#[test]
fn values_that_look_alike_can_differ() {
    let pairs = [
        ("1", "-1"),
        ("1", "1.00000000000000000000000000000000000000001"),
        ("1e99999999999999999999999999999999999999999", "1e99999999999999999999999999999999999999998"),
        ("1e5", "1e-5"),
        ("1", r#""1""#),
        ("0", "false"),
        ("[]", "{}"),
        ("[1,2]", "[2,1]"),
        ("[[1],2]", "[1,[2]]"),
        (r#""a""#, r#""A""#),
        (r#"{"a":1,"a":1,"a":2}"#, r#"{"a":1,"a":2,"a":2}"#),
        (r#"{"a":1}"#, r#"{"a":1,"a":1}"#),
        (r#"{"a":1,"b":2}"#, r#"{"a":2,"b":1}"#),
        ("{\"\u{e9}\":1}", "{\"e\u{301}\":1}"),
    ];
    for (left, right) in pairs {
        assert!(!are_equal(left, right) && !are_equal(right, left), "{left} and {right}");
    }
}

#[test]
fn a_refused_text_is_equal_to_nothing_and_different_from_nothing() {
    assert_eq!((equal_texts(b"01", b"1"), equal_texts(b"1", b"01"), equal_texts(b"", b"")), (None, None, None));
}
