use crate::{
    document::Document,
    raw_value::RawValue,
    raw_view::RawView,
    value_ref::{ValueRef, View},
};
use alloc::{format, string::String, vec::Vec};

/// Asserts that a look into `raw` gives what `value` has, at every depth. Both are the same part of one text.
fn is_same(raw: &RawValue, value: ValueRef<'_>) {
    assert_eq!(value.source(), Some(raw.as_str()));
    assert_eq!(raw.kind(), value.kind());
    match (raw.view(), value.view()) {
        (RawView::Null, View::Null) => {}
        (RawView::Bool(raw), View::Bool(bool)) => assert_eq!(raw, bool),
        (RawView::Number(raw), View::Number(number)) => assert_eq!(raw.as_str(), number.as_str()),
        (RawView::String(raw), View::String(string)) => assert_eq!(raw, string),
        (RawView::Array(raws), View::Array(items)) => {
            let raws: Vec<_> = raws.collect();
            assert_eq!(raws.len(), items.len());
            raws.into_iter().zip(items).for_each(|(raw, item)| is_same(raw, item));
        }
        (RawView::Object(raws), View::Object(members)) => {
            let raws: Vec<_> = raws.collect();
            assert_eq!(raws.len(), members.len());
            for ((raw_key, raw), (key, value)) in raws.into_iter().zip(members) {
                assert_eq!(raw_key, key);
                is_same(raw, value);
            }
        }
        (raw, view) => panic!("{raw:?} is no {view:?}"),
    }
}

#[test]
fn a_look_into_a_text_gives_what_a_document_has() {
    for text in [
        "null",
        " true ",
        "false",
        "-0.50e+3",
        r#""""#,
        r#""\"\\\u00e9\ud83d\ude00é""#,
        "[]",
        "{}",
        "[ ]",
        "{\n}",
        "[1]",
        "[ 1 ,\t2\r\n,3 ]",
        r#"[null,true,false,"",[],{},-1]"#,
        r#"[ "]" , "}" , "\"]" , [ "[" ] , { "}" : "{" } ]"#,
        r#"{"a":1,"a":2,"\u0061":3,"":{"":[{}]}}"#,
        r#"{ "a\\" : "b\\" , "c\\\"" : [ 1 , [ 2 ] ] }"#,
        r#"{"é":"ü","\n":"\n"}"#,
    ] {
        is_same(RawValue::parse(text).unwrap(), Document::parse(text).unwrap().root());
    }
}

/// The strings end at every position of a block of 64 bytes, and the brackets in them don't count.
#[test]
fn parts_of_every_length_are_found() {
    for length in (0..150).step_by(if cfg!(miri) { 7 } else { 1 }) {
        let filler = "x]}\\\"".repeat(length / 5) + &"é".repeat(length % 5);
        let text = format!("{{\"{filler}\" : [\"{filler}\",{length}], \"k\":{{\"{filler}\":\"{filler}\"}}}}");
        is_same(RawValue::parse(&text).unwrap(), Document::parse(&text).unwrap().root());
    }
}

#[test]
fn an_iterator_that_has_ended_stays_ended() {
    let RawView::Array(mut items) = RawValue::parse("[1]").unwrap().view() else {
        panic!("an array");
    };
    assert_eq!(format!("{items:?}"), "[1]");
    assert!(items.next().is_some() && items.next().is_none() && items.next().is_none());
    let RawView::Object(mut members) = RawValue::parse(r#"{"a":1}"#).unwrap().view() else {
        panic!("an object");
    };
    assert_eq!(format!("{members:?}"), r#"{"a": 1}"#);
    assert!(members.next().is_some() && members.next().is_none() && members.next().is_none());
}

#[test]
fn a_deep_value_is_passed_over_without_recursion() {
    let levels = if cfg!(miri) { 500 } else { 200_000 };
    let deep: String = "[".repeat(levels) + &"]".repeat(levels);
    let text = format!("[{deep},1]");
    let RawView::Array(items) = RawValue::parse(&text).unwrap().view() else {
        panic!("an array");
    };
    assert!(items.map(RawValue::as_str).eq([deep.as_str(), "1"]));
}
