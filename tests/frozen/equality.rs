//! What `==`, `is_identical` and `Hash` compare.

use jstrict::{Document, NumberBuf, Str, Value, ValueRef, json};
use std::{
    collections::{BTreeMap, HashMap},
    hash::{BuildHasher, RandomState},
};

/// Whether two texts hold equal values, and whether these are identical. The side on which each one stands does not count.
fn compare(left: &str, right: &str) -> (bool, bool) {
    let (left, right) = (Value::parse(left).unwrap(), Value::parse(right).unwrap());
    let answers = [(&left, &right), (&right, &left)].map(|(one, other)| (one == other, one.is_identical(other)));
    assert_eq!(answers[0], answers[1]);
    answers[0]
}

#[test]
fn equal_values_have_the_same_meaning() {
    for (left, right) in [
        ("1", "1.0"),
        ("100", "1E2"),
        ("0", "-0"),
        ("0.0e5", "-0e-9"),
        ("[1e400,2]", "[10e399,2.0]"),
        (r#"{"a":1,"b":{"c":2,"d":3}}"#, r#"{"b":{"d":3,"c":2},"a":1}"#),
    ] {
        assert_eq!(compare(left, right), (true, false), "{left} and {right}");
    }
    for (left, right) in [
        ("1", "\"1\""),
        ("1", "true"),
        ("0", "null"),
        ("[]", "{}"),
        ("1", "-1"),
        ("0.1", "0.10000000000000000000000000000000000001"),
        ("1152921504606846976", "1152921504606847000"),
        ("1e400", "1e401"),
        ("\"a\"", "\"A\""),
        ("\"\u{e9}\"", "\"e\u{301}\""),
        ("[1,2]", "[2,1]"),
        ("[1]", "[1,1]"),
        (r#"{"a":1}"#, r#"{"b":1}"#),
        (r#"{"a":null}"#, "{}"),
    ] {
        assert_eq!(compare(left, right), (false, false), "{left} and {right}");
    }
}

#[test]
fn members_with_a_duplicate_key_match_one_to_one() {
    assert_eq!(compare(r#"{"a":1,"b":0,"a":2}"#, r#"{"a":2,"a":1,"b":0}"#), (true, false));
    assert_eq!(compare(r#"{"a":1,"a":[2],"a":3}"#, r#"{"a":[2],"a":3,"a":1}"#), (true, false));
    assert_eq!(compare(r#"{"a":1,"a":1}"#, r#"{"a":1}"#), (false, false));
    assert_eq!(compare(r#"{"a":1,"a":1}"#, r#"{"a":1,"a":2}"#), (false, false));
    assert_eq!(compare(r#"{"a":1,"a":1,"a":2}"#, r#"{"a":1,"a":2,"a":2}"#), (false, false));
}

#[test]
fn identical_values_differ_in_whitespace_and_escapes_alone() {
    assert_eq!(
        compare(r#"{"a":[1.50,"/"],"b":{}}"#, "{ \"\\u0061\" :\n[1.50, \"\\/\"], \"b\":{} }"),
        (true, true)
    );
    assert_eq!(compare("1.50", "1.5"), (true, false));
    assert_eq!(compare("1e2", "1E2"), (true, false));
    assert_eq!(compare(r#"[{"a":1,"b":2}]"#, r#"[{"b":2,"a":1}]"#), (true, false));
    assert_eq!(compare(r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#), (true, false));
}

#[test]
fn a_value_a_document_and_a_reference_give_the_same_answers() {
    for (left, right, equal, identical) in [
        (r#"{"a":[1.0,"b"],"c":null}"#, r#"{"c":null,"a":[1,"\u0062"]}"#, true, false),
        (r#"[{"a":1,"a":2}]"#, r#"[ {"a":1,"a":2} ]"#, true, true),
        (r#"{"a":[1,2]}"#, r#"{"a":[1,3]}"#, false, false),
    ] {
        let (value, document) = (Value::parse(left).unwrap(), Document::parse(left).unwrap());
        let (other_value, other_document) = (Value::parse(right).unwrap(), Document::parse(right).unwrap());
        let sides = [ValueRef::from(&value), document.root()];
        for (side, other) in sides
            .into_iter()
            .flat_map(|side| [(side, ValueRef::from(&other_value)), (side, other_document.root())])
        {
            assert_eq!((side == other, side.is_identical(other)), (equal, identical), "{left} and {right}");
        }
        assert_eq!(
            [
                value == other_value,
                value == other_document,
                document == other_value,
                document == other_document
            ],
            [equal; 4]
        );
        assert_eq!(
            [
                value.is_identical(&other_value),
                value.is_identical(&other_document),
                document.is_identical(&other_value),
                document.is_identical(&other_document)
            ],
            [identical; 4]
        );
    }
}

#[test]
fn a_value_is_equal_to_the_text_the_bool_or_the_integer_that_it_is() {
    /// Whether a value, a `ValueRef` and a reference to each of them are equal to what stands on the right.
    macro_rules! equal {
        ($text:expr, $plain:expr) => {{
            let (value, document) = (Value::parse($text).unwrap(), Document::parse($text).unwrap());
            let (reference, root) = (ValueRef::from(&value), document.root());
            let answers = [
                value == $plain,
                &value == $plain,
                reference == $plain,
                &reference == $plain,
                root == $plain,
                &root == $plain,
            ];
            assert!(answers == [true; 6] || answers == [false; 6], "{} has {answers:?}", $text);
            answers[0]
        }};
    }
    let name = String::from("a\n");
    assert!(equal!(r#""a\n""#, "a\n") && equal!(r#""\u0061\n""#, name) && equal!(r#""a\n""#, &name));
    assert!(!equal!(r#""A""#, "a") && !equal!("[\"a\"]", "a") && !equal!("1", "1") && !equal!("null", "null"));
    assert!(equal!("true", true) && equal!("false", false));
    assert!(!equal!("true", false) && !equal!("\"true\"", true) && !equal!("1", true) && !equal!("null", false));
    assert!(equal!("7", 7) && equal!("7.0", 7_u8) && equal!("70e-1", 7_i64) && equal!("-0", 0) && equal!("-7", -7));
    assert!(!equal!("7.5", 7) && !equal!("\"7\"", 7) && !equal!("[7]", 7) && !equal!("null", 0));
    assert!(equal!("340282366920938463463374607431768211455", u128::MAX) && !equal!("256", 0_u8) && !equal!("-1", u64::MAX));
    let (value, document, text) = (Value::from("a"), Document::parse(r#""a""#).unwrap(), String::from("a"));
    let (root, name, value_there, text_there) = (document.root(), text.as_str(), &value, &text);
    assert!(name == value && *name == value && text == value && text_there == value);
    assert!(name == value_there && text == value_there && text_there == value_there);
    assert!(name == root && *name == root && text == root && text_there == root);
    let root_there = &root;
    assert!(name == root_there && text == root_there && text_there == root_there);
    assert!(*name == value_there && *name == root_there);
    assert!(value_there == *name && root_there == *name);
    let list = json!(["a", "b", 7]);
    assert_eq!(list.as_array().unwrap().iter().filter(|item| item == "a").count(), 1);
    assert!("b" != value && "\"a\"" != value && "b" != root && "1" != Value::from(1));
    let order = Value::parse(r#"{"id":7,"open":true,"name":"roof"}"#).unwrap();
    let read = |key| order.get_required(key).unwrap();
    assert!(read("id") == 7 && read("open") == true && read("name") == "roof");
    let numbers = Document::parse("[7,8,7.0]").unwrap();
    assert_eq!(numbers.root().as_array().unwrap().iter().filter(|number| number == 7).count(), 2);
}

#[test]
fn equal_values_have_equal_hashes_in_every_type() {
    let (left, right) = (r#"{"a":[1,{}],"b":"c","b":null}"#, r#"{"b":null,"b":"\u0063","a":[1.0,{}]}"#);
    let (value, document) = (Value::parse(left).unwrap(), Document::parse(right).unwrap());
    let hasher = RandomState::new();
    assert!(value == document && document.root() == value);
    assert_eq!(hasher.hash_one(&value), hasher.hash_one(&document));
    assert_eq!(hasher.hash_one(&value), hasher.hash_one(document.root()));
    assert_eq!(hasher.hash_one(value.as_object()), hasher.hash_one(document.root().as_object()));
}

#[test]
fn a_str_and_a_number_are_found_by_a_reference() {
    let (text, std) = (Str::from("b"), String::from("b"));
    assert_eq!(
        [text == *"b", text == "b", text == std, *"b" == text, "b" == text, std == text, text == "B"],
        [true, true, true, true, true, true, false]
    );
    let mut texts = ["b", "a\u{1d11e}", "a\u{ff5e}", "", "B"].map(Str::from);
    texts.sort();
    assert_eq!(texts, ["", "B", "a\u{ff5e}", "a\u{1d11e}", "b"].map(Str::from));
    assert_eq!(HashMap::from([(Str::from("b"), 1)]).get("b"), Some(&1));
    assert_eq!(BTreeMap::from([(Str::from("a"), 1), (Str::from("b"), 2)]).get("b"), Some(&2));
    let (short, long): (NumberBuf, NumberBuf) = ("1".parse().unwrap(), "1.0".parse().unwrap());
    assert_eq!([short == long, *short == *long, short == *long, *short == long], [true; 4]);
    assert_eq!(HashMap::from([(short, 1)]).get(&*long), Some(&1));
}
