//! The examples of RFC 6901, and texts that are no pointers.

use jstrict::Value;

use super::values_at;

/// What a pointer names, as compact texts.
fn texts_at(text: &str, pointer: &str) -> Vec<String> {
    let value = Value::parse(text).unwrap();
    values_at((&value).into(), pointer).iter().map(ToString::to_string).collect()
}

/// The document and the pointers of section 5, except for the one of the whole document.
#[test]
fn the_pointers_of_the_standard_name_its_values() {
    let document = r#"{
        "foo": ["bar", "baz"], "": 0, "a/b": 1, "c%d": 2, "e^f": 3, "g|h": 4, "i\\j": 5, "k\"l": 6, " ": 7, "m~n": 8
    }"#;
    for (pointer, value) in [
        ("/foo", r#"["bar","baz"]"#),
        ("/foo/0", r#""bar""#),
        ("/", "0"),
        ("/a~1b", "1"),
        ("/c%d", "2"),
        ("/e^f", "3"),
        ("/g|h", "4"),
        ("/i\\j", "5"),
        ("/k\"l", "6"),
        ("/ ", "7"),
        ("/m~0n", "8"),
    ] {
        assert_eq!(texts_at(document, pointer), [value], "{pointer}");
    }
    assert_eq!(texts_at("[1]", ""), ["[1]"]);
}

/// Section 4 takes `~01` for `~1`, because the slashes come first.
#[test]
fn a_tilde_in_front_of_a_digit_stays_one() {
    assert_eq!(texts_at(r#"{"~1": 1, "/": 2, "~01": 3}"#, "/~01"), ["1"]);
    assert_eq!(texts_at(r#"{"~1": 1, "/": 2, "~01": 3}"#, "/~1"), ["2"]);
    assert_eq!(texts_at(r#"{"~1": 1, "/": 2, "~01": 3}"#, "/~001"), ["3"]);
}

#[test]
fn a_duplicate_key_names_each_of_its_values() {
    assert_eq!(texts_at(r#"{"a": [1], "b": 2, "a": [3, 4]}"#, "/a/0"), ["1", "3"]);
}

#[test]
fn a_text_that_is_no_pointer_or_leads_nowhere_names_nothing() {
    for pointer in ["a", "0", "/a/00", "/a/+0", "/a/-", "/a/", "/a/2", "/b/0", "/c", "/~", "/~2", "/a~"] {
        assert_eq!(texts_at(r#"{"a": [1, 2], "b": 3, "~": 4, "~2": 5, "a~": 6}"#, pointer), [""; 0], "{pointer}");
    }
}
