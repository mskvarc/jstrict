//! Everything that `==`, `Hash` and `is_identical` take, on the pairs that the standards decide.

use std::collections::{HashMap, HashSet};

use jstrict::{Array, ArrayRef, Document, Number, NumberBuf, Object, ObjectRef, Str, Value, ValueRef};

use crate::{have_one_hash, value};

/// Pairs of equal values. RFC 6902 section 4.6 compares numbers by value and objects without regard to order, and JSON
/// Schema 2020-12 core section 4.2.2 does so too.
const EQUAL: [(&str, &str); 7] = [
    ("null", " null "),
    ("[1, 100, 0]", "[1.0,1e2,-0]"),
    (r#""\u0061\/""#, r#""a/""#),
    (r#"{"a":1,"b":[true]}"#, r#"{"b":[true],"a":1}"#),
    (r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#),
    (r#"{"a":{"b":1,"b":2},"a":{"b":2}}"#, r#"{"a":{"b":2},"a":{"b":2,"b":1}}"#),
    ("{}", "{ }"),
];

/// Pairs of different values, which the same sections tell apart.
const DIFFERENT: [(&str, &str); 18] = [
    ("null", "false"),
    ("0", "false"),
    ("1", "\"1\""),
    ("1", "1.0000000000000000000000000001"),
    ("\"a\"", "\"A\""),
    (r#""\n""#, r#""\t""#),
    (r#"["a\n",1]"#, r#"["b\n",1]"#),
    (r#"{"\n":1}"#, r#"{"\t":1}"#),
    ("[]", "{}"),
    ("[1,2]", "[2,1]"),
    ("[1]", "[1,1]"),
    ("[[1],2]", "[1,[2]]"),
    ("[[1],2]", "[[1,2]]"),
    (r#"{"a":1}"#, r#"{"a":1,"b":1}"#),
    (r#"{"a":1,"b":2}"#, r#"{"a":2,"b":1}"#),
    (r#"{"a":1}"#, r#"{"a":1,"a":1}"#),
    (r#"{"a":1,"a":1,"a":2}"#, r#"{"a":1,"a":2,"a":2}"#),
    (r#"{"a":1,"a":2}"#, r#"{"a":1,"b":2}"#),
];

#[test]
fn every_way_to_compare_two_values_gives_the_answer_of_the_standards() {
    for ((left, right), expected) in EQUAL.map(|pair| (pair, true)).into_iter().chain(DIFFERENT.map(|pair| (pair, false))) {
        for (left, right) in [(left, right), (right, left)] {
            let (value, other) = (value(left), value(right));
            let (document, another) = (Document::parse(left).unwrap(), Document::parse(right).unwrap());
            let (reference, root) = (ValueRef::from(&value), another.root());
            let (by_value, by_document) = ((&value, &other), (&document, &another));
            let answers = [
                value == other,
                document == another,
                value == another,
                document == other,
                reference == root,
                reference == other,
                reference == another,
                value == root,
                document == root,
                value == by_value.1,
                by_value.0 == other,
                document == by_document.1,
                by_value.0 == another,
                by_document.0 == other,
                reference == by_value.1,
                by_value.0 == root,
                reference.view() == root.view(),
            ];
            assert_eq!(answers, [expected; 17], "{left} == {right}");
            if expected {
                assert!(have_one_hash(&value, &another), "{left} and {right}");
                assert!(have_one_hash(&reference, &root) && have_one_hash(&document, &root), "{left} and {right}");
            }
        }
    }
}

#[test]
fn a_container_is_compared_and_hashed_without_the_value_around_it() {
    let (left, right) = (value(r#"[{"a":1,"b":2}]"#), Document::parse(r#"[{"b":2.0,"a":1}]"#).unwrap());
    let (array, reference) = (Array::try_from(left).unwrap(), ArrayRef::try_from(right.root()).unwrap());
    assert_eq!([array == reference, reference == array, reference == ArrayRef::from(&array)], [true; 3]);
    assert!(array == array.clone() && have_one_hash(&array, &reference));
    let (object, reference) = (
        Object::try_from(array[0].clone()).unwrap(),
        ObjectRef::try_from(reference.iter().next().unwrap()).unwrap(),
    );
    assert_eq!([object == reference, reference == object, reference == ObjectRef::from(&object)], [true; 3]);
    assert!(object == object.clone() && have_one_hash(&object, &reference));
    assert!(have_one_hash(&object, &Value::from(&object)));
    assert!(Array::new() != array && Object::new() != object);
}

#[test]
fn a_number_is_compared_whether_it_is_borrowed_or_not() {
    for (left, right, expected) in [
        ("1", "1.0", true),
        ("1e2", "100", true),
        ("1", "2", false),
        ("-1", "1", false),
        ("0.1", "0.10000000000000000001", false),
    ] {
        let (left, right): (NumberBuf, NumberBuf) = (left.parse().unwrap(), right.parse().unwrap());
        let (borrowed, other): (&Number, &Number) = (&left, &right);
        let answers = [
            left == right,
            borrowed == other,
            left == *other,
            *borrowed == right,
            left == other,
            borrowed == right,
        ];
        assert_eq!(answers, [expected; 6], "{left} == {right}");
        assert!(
            !expected || have_one_hash(&left, &borrowed) && have_one_hash(&left, &other),
            "{left} and {right}"
        );
    }
}

#[test]
fn a_map_finds_a_value_in_every_spelling_and_a_key_by_its_text() {
    let values: HashSet<Value> = [r#"{"a":1,"b":[]}"#, "1e2", "[1,2]"].map(value).into();
    for found in [r#"{"b":[],"a":1.0}"#, "100", "[1,2]"] {
        assert!(values.contains(&value(found)), "{found}");
    }
    assert!(!values.contains(&value("[2,1]")));
    let keys: HashMap<Str, i32> = [(Str::from("naïve"), 1), (Str::from(""), 2)].into();
    assert_eq!((keys.get("naïve"), keys.get(""), keys.get("naive")), (Some(&1), Some(&2), None));
    assert!(have_one_hash(&Str::from("naïve"), &"naïve"));
}

#[test]
fn identical_values_have_the_same_numbers_and_the_same_order() {
    let same = r#"{"a":[1.50,"\u0061",null],"b":{"a":true,"a":false}}"#;
    let spaced = "{ \"\\u0061\" : [1.50, \"a\",\tnull] ,\n\"b\":{\"a\":true,\"a\":false}}";
    let (value, document) = (value(same), Document::parse(spaced).unwrap());
    assert!(value.is_identical(&document) && document.root().is_identical(&value) && value.is_identical(&value));
    for other in [
        r#"{"a":[1.5,"a",null],"b":{"a":true,"a":false}}"#,
        r#"{"b":{"a":true,"a":false},"a":[1.50,"a",null]}"#,
        r#"{"a":[1.50,"a",null],"b":{"a":false,"a":true}}"#,
        r#"{"a":[1.50,"a",null],"b":{"a":true}}"#,
        r#"{"a":[1.50,"a"],"b":{"a":true,"a":false}}"#,
        r#"{"a":[1.50,"\u0062",null],"b":{"a":true,"a":false}}"#,
        r#"{"a":[1.50,"a",null],"\u0063":{"a":true,"a":false}}"#,
    ] {
        assert!(!value.is_identical(&crate::value(other)), "{other}");
        assert!(!document.root().is_identical(&Document::parse(other).unwrap()), "{other}");
    }
}
