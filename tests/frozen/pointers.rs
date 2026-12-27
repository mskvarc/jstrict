//! JSON Pointer, and the items of an array by their number.

use jstrict::{Document, Kind, ShapeErrorKind, Value, ValueRef, json};

/// The document of RFC 6901 section 5.
const STANDARD: &str = r#"{"foo":["bar","baz"],"":0,"a/b":1,"c%d":2,"e^f":3,"g|h":4,"i\\j":5,"k\"l":6," ":7,"m~n":8}"#;

#[test]
fn a_pointer_leads_to_what_the_standard_says() {
    let document = Document::parse(STANDARD).unwrap();
    let mut value = Value::from(&document);
    let whole = value.clone();
    for (pointer, expected) in [
        ("", whole),
        ("/foo", json!(["bar", "baz"])),
        ("/foo/0", json!("bar")),
        ("/", json!(0)),
        ("/a~1b", json!(1)),
        ("/c%d", json!(2)),
        ("/e^f", json!(3)),
        ("/g|h", json!(4)),
        ("/i\\j", json!(5)),
        ("/k\"l", json!(6)),
        ("/ ", json!(7)),
        ("/m~0n", json!(8)),
    ] {
        assert_eq!(document.pointer(pointer).unwrap(), expected, "{pointer}");
        assert_eq!(document.root().pointer(pointer).unwrap(), expected, "{pointer}");
        assert_eq!(ValueRef::from(&value).pointer(pointer).unwrap(), expected, "{pointer}");
        assert_eq!(value.pointer(pointer), Ok(&expected), "{pointer}");
        assert_eq!(value.pointer_mut(pointer).as_deref(), Ok(&expected), "{pointer}");
    }
}

#[test]
fn a_step_that_leads_nowhere_is_an_error_at_the_value_it_starts_from() {
    let document = Document::parse("{\"a\":[1,[]],\n\"b\":1,\"b\":2,\"~1\":{}}").unwrap();
    let mut value = Value::from(&document);
    for (pointer, kind, place) in [
        ("a", ShapeErrorKind::InvalidPointer, None),
        ("/a~", ShapeErrorKind::InvalidPointer, None),
        ("/a~2", ShapeErrorKind::InvalidPointer, None),
        ("/a/2", ShapeErrorKind::MissingItem, Some((1, 6))),
        ("/a/-", ShapeErrorKind::MissingItem, Some((1, 6))),
        ("/a/00", ShapeErrorKind::MissingItem, Some((1, 6))),
        ("/a/+0", ShapeErrorKind::MissingItem, Some((1, 6))),
        ("/a/", ShapeErrorKind::MissingItem, Some((1, 6))),
        ("/a/1/0", ShapeErrorKind::MissingItem, Some((1, 9))),
        ("/a/0/0", ShapeErrorKind::WrongKind, Some((1, 7))),
        ("/c", ShapeErrorKind::MissingKey, Some((1, 1))),
        ("/~01/c", ShapeErrorKind::MissingKey, Some((2, 18))),
        ("/b", ShapeErrorKind::DuplicateKey, Some((2, 7))),
    ] {
        let error = document.pointer(pointer).unwrap_err();
        assert_eq!((error.kind(), error.location().map(|at| (at.line(), at.column()))), (kind, place), "{pointer}");
        let without_place = [value.pointer(pointer).unwrap_err(), ValueRef::from(&value).pointer(pointer).unwrap_err()];
        for error in without_place {
            assert_eq!((error.kind(), error.location()), (kind, None), "{pointer}");
        }
        assert_eq!(value.pointer_mut(pointer).unwrap_err().kind(), kind, "{pointer}");
        let error = value.pointer(pointer).unwrap_err();
        let last = pointer.rsplit('/').next();
        assert_eq!(error.step(), last.filter(|_| kind == ShapeErrorKind::MissingItem), "{pointer}");
    }
    let error = document.pointer("/a/0/0").unwrap_err();
    assert_eq!((error.expected(), error.found()), (Some(Kind::Object), Some(Kind::Number)));
}

#[test]
fn a_pointer_to_change_changes_the_value() {
    let mut value = json!({"a": [1, {"b": 2}]});
    *value.pointer_mut("/a/1/b").unwrap() = "new".into();
    *value.pointer_mut("/a/0").unwrap() = Value::Null;
    assert_eq!(value, json!({"a": [null, {"b": "new"}]}));
    *value.pointer_mut("").unwrap() = 7.into();
    assert_eq!(value, json!(7));
}

#[test]
fn every_path_of_a_walk_without_duplicates_leads_back_to_its_value() {
    let document = Document::parse(STANDARD).unwrap();
    let mut walk = document.walk();
    while let Some(value) = walk.next() {
        assert_eq!(document.pointer(&walk.path()).unwrap().span(), value.span());
        let place = value.location().unwrap();
        assert_eq!(document.pointer(&place.path_in(STANDARD)).unwrap().span(), value.span());
    }
}

#[test]
fn an_array_gives_the_item_at_an_index_the_first_and_the_last() {
    let document = Document::parse("[[1,2],{\"a\":3},\"x\"]").unwrap();
    let value = Value::from(&document);
    for items in [document.root().as_array().unwrap(), ValueRef::from(&value).as_array().unwrap()] {
        let expected = [json!([1, 2]), json!({"a": 3}), json!("x")];
        for (index, expected) in expected.iter().enumerate() {
            assert_eq!(items.get(index), Some(expected.into()));
        }
        assert_eq!([items.get(3), items.get(usize::MAX)], [None, None]);
        assert_eq!((items.first(), items.last()), (items.get(0), items.get(2)));
    }
    let empty = json!([]);
    let items = ValueRef::from(&empty).as_array().unwrap();
    assert_eq!((items.first(), items.last(), items.get(0)), (None, None, None));
}
