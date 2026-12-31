//! A look into JSON that is kept as its text.

use jstrict::{Document, Kind, RawValue, RawView, Value, ValueRef, json};
use std::borrow::Cow;

/// Every kind of value, whitespace in every place, a duplicate key and an escape in a key and in a string.
const TEXT: &str = "{ \"a\" : [ 1.50 , \"x\\n\" , \"y\" , { } ,[]] ,\n\"\\u0061\":null,\"b\":{\"c\":true, \"d\" :-0 } }";

/// The value that `raw` stands for, put together from what its views give.
#[expect(unreachable_patterns, reason = "the last arm stays, because no line of a frozen test may go")]
fn value_of(raw: &RawValue) -> Value {
    match raw.view() {
        RawView::Null => Value::Null,
        RawView::Bool(bool) => bool.into(),
        RawView::Number(number) => number.into(),
        RawView::String(string) => string.into(),
        RawView::Array(items) => items.map(value_of).collect::<Vec<_>>().into(),
        RawView::Object(members) => Value::Object(members.map(|(key, value)| (key, value_of(value))).collect()),
        other => panic!("a new kind of JSON: {other:?}"),
    }
}

#[test]
fn a_view_has_the_parts_of_the_value_in_their_order() {
    let raw = RawValue::parse(TEXT).unwrap();
    assert!(value_of(raw).is_identical(&Value::parse(TEXT).unwrap()));
    for value in Document::parse(TEXT).unwrap().walk() {
        let raw = value.raw().unwrap();
        assert_eq!(raw.kind(), value.kind());
        assert!(ValueRef::from(&value_of(raw)).is_identical(value));
    }
}

#[test]
fn a_part_is_the_text_as_written_and_lives_as_long_as_the_whole() {
    /// The value of the first member, which outlives the view.
    fn first(raw: &RawValue) -> Option<&RawValue> {
        if let RawView::Object(mut members) = raw.view() {
            members.next().map(|(_, value)| value)
        } else {
            None
        }
    }
    let raw = RawValue::parse(TEXT).unwrap();
    let part = first(raw).unwrap();
    assert_eq!(part.as_str(), "[ 1.50 , \"x\\n\" , \"y\" , { } ,[]]");
    assert!(raw.as_str().as_bytes().as_ptr_range().contains(&part.as_str().as_ptr()));
    assert_eq!(part.kind(), Kind::Array);
}

#[test]
fn a_string_and_a_key_borrow_unless_they_have_an_escape() {
    let is_borrowed = |text: &Cow<'_, str>| matches!(text, Cow::Borrowed(_));
    let RawView::Object(members) = RawValue::parse(TEXT).unwrap().view() else {
        panic!("an object");
    };
    assert!(
        members
            .map(|(key, _)| (is_borrowed(&key), key))
            .eq([(true, "a".into()), (false, "a".into()), (true, "b".into())])
    );
    for (text, expected) in [("\"y\"", true), ("\"\\u0079\"", false)] {
        let RawView::String(string) = RawValue::parse(text).unwrap().view() else {
            panic!("a string");
        };
        assert_eq!((&*string, is_borrowed(&string)), ("y", expected));
    }
}

#[test]
fn two_texts_are_equivalent_when_their_values_are_equal() {
    let texts = [
        TEXT,
        "[1,2]",
        "[2,1]",
        "[1.0,20e-1]",
        r#"{"a":1,"b":[2]}"#,
        r#"{"b":[2.0],"\u0061":1}"#,
        r#""a""#,
        r#""\u0061""#,
        "null",
    ];
    for one in texts {
        for other in texts {
            let expected = Value::parse(one).unwrap() == Value::parse(other).unwrap();
            let (one, other) = (RawValue::parse(one).unwrap(), RawValue::parse(other).unwrap());
            assert_eq!(one.is_equivalent(other), expected, "{one} and {other}");
        }
    }
}

#[test]
fn one_value_or_many_are_the_items_of_an_array_or_the_value_itself() {
    let document = Document::parse(r#"{"many":["a",["b"],null],"none":[],"one":"a","null":null,"object":{"a":[1]}}"#).unwrap();
    let value = Value::from(&document);
    for root in [document.root(), ValueRef::from(&value)] {
        for (key, expected) in [
            ("many", json!(["a", ["b"], null])),
            ("none", json!([])),
            ("one", json!(["a"])),
            ("null", json!([null])),
            ("object", json!([{"a": [1]}])),
        ] {
            let mut values = root.get_required(key).unwrap().one_or_many();
            let items = ValueRef::from(&expected).as_array().unwrap();
            assert_eq!(values.len(), items.len(), "{key}");
            assert!(values.by_ref().eq(items), "{key}");
            assert_eq!((values.next(), values.len()), (None, 0), "{key}");
        }
    }
}

#[test]
fn a_match_on_the_six_kinds_of_a_view_is_complete() {
    let kinds = ["null", "true", "1.50", "\"a\"", "[1]", "{\"a\":1}"].map(|text| match RawValue::parse(text).unwrap().view() {
        RawView::Null => Kind::Null,
        RawView::Bool(_) => Kind::Bool,
        RawView::Number(_) => Kind::Number,
        RawView::String(_) => Kind::String,
        RawView::Array(_) => Kind::Array,
        RawView::Object(_) => Kind::Object,
    });
    assert_eq!(kinds, [Kind::Null, Kind::Bool, Kind::Number, Kind::String, Kind::Array, Kind::Object]);
}
