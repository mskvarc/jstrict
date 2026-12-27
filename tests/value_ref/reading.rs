//! What each reading method says, on a document and on a value of the same text.

use jstrict::{ArrayRef, Document, Kind, Number, ObjectRef, ShapeError, ShapeErrorKind, Value, ValueRef, View};

/// Runs `check` on the document and on the value of `text`.
fn on_both(text: &str, check: impl Fn(ValueRef<'_>)) {
    check(Document::parse(text).unwrap().root());
    check(ValueRef::from(&Value::parse(text).unwrap()));
}

/// Like [`on_both`], for the text of an object.
fn on_both_objects(text: &str, check: impl Fn(ObjectRef<'_>)) {
    on_both(text, |root| check(root.as_object().unwrap()));
}

/// The text of a number.
fn digits(value: ValueRef<'_>) -> Option<&str> {
    value.as_number().map(Number::as_str)
}

#[test]
fn a_value_of_each_kind_answers_for_its_kind_alone() {
    let kinds = [
        ("null", Kind::Null),
        ("true", Kind::Bool),
        ("false", Kind::Bool),
        ("-1.50e3", Kind::Number),
        (r#""a\nb""#, Kind::String),
        ("[1, []]", Kind::Array),
        (r#"{"a": 1}"#, Kind::Object),
    ];
    for (text, kind) in kinds {
        on_both(text, |root| {
            assert_eq!(root.kind(), kind);
            let answers = [
                root.is_null(),
                root.as_bool().is_some(),
                root.as_number().is_some(),
                root.as_str().is_some(),
                root.as_array().is_some(),
                root.as_object().is_some(),
            ];
            let expected = [Kind::Null, Kind::Bool, Kind::Number, Kind::String, Kind::Array, Kind::Object].map(|other| other == kind);
            assert_eq!(answers, expected, "{text}");
        });
    }
}

#[test]
fn a_scalar_gives_its_content() {
    on_both("true", |root| assert_eq!(root.as_bool(), Some(true)));
    on_both("false", |root| assert_eq!(root.as_bool(), Some(false)));
    on_both("-1.50E+3", |root| assert_eq!(digits(root), Some("-1.50E+3")));
    on_both(r#""""#, |root| assert_eq!(root.as_str(), Some("")));
    on_both("\"caf\u{e9}\"", |root| assert_eq!(root.as_str(), Some("caf\u{e9}")));
    on_both(r#""\ud83d\ude00\t\/""#, |root| assert_eq!(root.as_str(), Some("\u{1f600}\t/")));
}

#[test]
fn a_view_has_the_content_of_its_kind() {
    on_both(r#"[null, true, 1.0, "\u0061", [2], {"b": 3}]"#, |root| {
        let View::Array(items) = root.view() else { panic!("no array") };
        let mut views = items.into_iter().map(ValueRef::view);
        assert!(matches!(views.next(), Some(View::Null)));
        assert!(matches!(views.next(), Some(View::Bool(true))));
        assert!(matches!(views.next(), Some(View::Number(number)) if number.as_str() == "1.0"));
        assert!(matches!(views.next(), Some(View::String("a"))));
        assert!(matches!(views.next(), Some(View::Array(items)) if items.iter().next().and_then(digits) == Some("2")));
        assert!(matches!(views.next(), Some(View::Object(object)) if object.get_last("b").and_then(digits) == Some("3")));
        assert!(views.next().is_none());
    });
}

#[test]
fn an_array_gives_its_items_in_order_and_steps_over_what_is_in_them() {
    on_both(r#"[1, [2, [3]], {"a": [4]}, [], {}, 5]"#, |root| {
        let array = root.as_array().unwrap();
        assert_eq!((array.len(), array.is_empty()), (6, false));
        let kinds: Vec<_> = array.iter().map(ValueRef::kind).collect();
        assert_eq!(kinds, [Kind::Number, Kind::Array, Kind::Object, Kind::Array, Kind::Object, Kind::Number]);
        assert_eq!(array.iter().nth(5).and_then(digits), Some("5"));

        let mut items = array.iter();
        for left in (0..6).rev() {
            assert!(items.next().is_some());
            assert_eq!((items.len(), items.size_hint()), (left, (left, Some(left))));
        }
        assert!(items.next().is_none() && items.next().is_none());
    });
    on_both("[ ]", |root| {
        let array = root.as_array().unwrap();
        assert_eq!((array.len(), array.is_empty(), array.iter().count()), (0, true, 0));
    });
}

#[test]
fn an_array_finds_an_item_by_a_walk_and_knows_how_many_are_left() {
    on_both("[0, [1], {\"a\": 2}, 3, 4]", |root| {
        let mut items = root.as_array().unwrap().iter();
        assert_eq!(items.nth(3).and_then(digits), Some("3"));
        assert_eq!((items.len(), items.clone().count()), (1, 1));
        assert!(items.nth(1).is_none() && items.next().is_none());
        assert!(root.as_array().unwrap().iter().nth(5).is_none());
    });
}

/// Adds up the numbers in an array and in an object, which may be of either representation.
macro_rules! sum {
    ($array:expr, $object:expr) => {{
        let mut sum = 0;
        for item in &$array {
            sum += u32::try_from(item).unwrap();
        }
        for (key, value) in &$object {
            sum += u32::try_from(value).unwrap() * u32::try_from(key.len()).unwrap();
        }
        sum
    }};
}

#[test]
fn the_same_loop_reads_values_and_references() {
    let texts = ["[1, 2]", r#"{"a": 10, "bc": 100}"#];
    let [array, object] = texts.map(|text| Value::parse(text).unwrap());
    let (array, object) = (array.as_array().unwrap(), object.as_object().unwrap());
    assert_eq!(sum!(*array, *object), 213);
    assert_eq!(sum!(ArrayRef::from(array), ObjectRef::from(object)), 213);
    let [array, object] = texts.map(|text| Document::parse(text).unwrap());
    assert_eq!(sum!(array.root().as_array().unwrap(), object.root().as_object().unwrap()), 213);
}

#[test]
fn an_object_gives_its_members_in_order_with_every_duplicate() {
    on_both_objects(r#"{"b": [1], "a": {"b": 2}, "\u0062": 3, "": 4}"#, |object| {
        assert_eq!((object.len(), object.is_empty()), (4, false));
        let keys = ["b", "a", "b", ""];
        let kinds = [Kind::Array, Kind::Object, Kind::Number, Kind::Number];
        assert!(object.iter().map(|(key, value)| (key, value.kind())).eq(keys.into_iter().zip(kinds)));
        assert!(object.into_iter().map(|(key, _)| key).eq(keys));
        assert!(object.keys().eq(keys) && object.values().map(ValueRef::kind).eq(kinds));
        assert!(
            object
                .members()
                .map(|member| (member.key(), member.value().kind()))
                .eq(keys.into_iter().zip(kinds))
        );

        let (mut pairs, mut members) = (object.iter(), object.members());
        for left in (0..4).rev() {
            assert!(pairs.next().is_some() && members.next().is_some());
            assert_eq!((pairs.len(), members.len()), (left, left));
        }
        assert!(pairs.next().is_none() && members.next().is_none());
    });
    on_both_objects("{ }", |object| {
        assert_eq!((object.len(), object.is_empty(), object.iter().count()), (0, true, 0));
        assert_eq!((object.members().count(), object.duplicates().count()), (0, 0));
        assert!(!object.contains_key(""));
    });
}

/// An object with few members is scanned, and one with many has an index.
#[test]
fn a_lookup_says_in_its_name_what_it_does_with_duplicates() {
    for others in [0, 100] {
        let others = (0..others).map(|number| format!(r#""{number}": null, "#)).collect::<Vec<_>>().concat();
        let text = format!(r#"{{"tag": 1, "id": 7, {others}"t\u0061g": 2, "tag": 3}}"#);
        on_both_objects(&text, |object| {
            assert!(object.contains_key("tag") && object.contains_key("id") && !object.contains_key("ta"));
            assert_eq!(object.get_last("tag").and_then(digits), Some("3"));
            assert!(object.get_all("tag").filter_map(digits).eq(["1", "2", "3"]));
            assert_eq!(object.get_all("tag").size_hint(), (1, Some(object.len())));
            assert_eq!(object.get_all("ta").size_hint(), (0, Some(0)));
            assert_eq!(object.duplicates().size_hint(), (0, Some(object.len())));
            assert!(object.duplicates().filter_map(|member| digits(member.value())).eq(["2", "3"]));
            assert_eq!(object.get_required("id").map(digits), Ok(Some("7")));
            assert_eq!(object.get_optional("id").map(|id| id.and_then(digits)), Ok(Some("7")));

            let kind = |answer: Result<ValueRef<'_>, ShapeError>| answer.unwrap_err().kind();
            assert_eq!(kind(object.get_required("tag")), ShapeErrorKind::DuplicateKey);
            assert_eq!(object.get_optional("tag").unwrap_err().kind(), ShapeErrorKind::DuplicateKey);
            assert_eq!(kind(object.get_required("ta")), ShapeErrorKind::MissingKey);
            assert!(object.get_optional("ta").is_ok_and(|found| found.is_none()));
            assert!(object.get_last("ta").is_none() && object.get_all("ta").next().is_none());
        });
    }
}

#[test]
fn a_lookup_in_another_kind_is_an_error_that_names_it() {
    for text in ["null", "true", "1", r#""a""#, r#"["a"]"#] {
        on_both(text, |root| {
            for error in [root.get_required("a").unwrap_err(), root.get_optional("a").unwrap_err()] {
                assert_eq!((error.expected(), error.found()), (Some(Kind::Object), Some(root.kind())));
            }
        });
    }
}

#[test]
fn a_reference_turns_into_the_types_of_rust() {
    on_both(r#"[true, "a\u0062", 1.0, 0.5, [0], {"a": 0}, 300]"#, |root| {
        let mut items = root.as_array().unwrap().iter();
        let mut next = || items.next().unwrap();
        assert_eq!(bool::try_from(next()), Ok(true));
        let string = next();
        assert_eq!((<&str>::try_from(string), String::try_from(string)), (Ok("ab"), Ok(String::from("ab"))));
        let one = next();
        assert_eq!((u8::try_from(one), i128::try_from(one)), (Ok(1), Ok(1)));
        let half = next();
        assert_eq!(f64::try_from(half), Ok(0.5));
        assert_eq!(u8::try_from(half).unwrap_err().kind(), ShapeErrorKind::UnrepresentableNumber);
        assert!(ArrayRef::try_from(next()).is_ok_and(|array| array.len() == 1));
        assert!(ObjectRef::try_from(next()).is_ok_and(|object| object.contains_key("a")));
        let error = u8::try_from(next()).unwrap_err();
        assert_eq!(error.number().map(Number::as_str), Some("300"));
    });
}

#[test]
fn a_copy_of_a_part_holds_that_part_alone() {
    let doc = Document::parse(r#"[1, {"a\n": [2.50, "\u00e9", {}, []], "a\n": null}, 3]"#).unwrap();
    let part = doc.root().as_array().unwrap().iter().nth(1).unwrap().to_value();
    let object = part.as_object().unwrap();
    assert!(
        object
            .iter()
            .map(|(key, value)| (key, value.kind()))
            .eq([("a\n", Kind::Array), ("a\n", Kind::Null)])
    );
    let items: Vec<_> = object.get_all("a\n").next().unwrap().as_array().unwrap().iter().map(ValueRef::from).collect();
    assert_eq!((digits(items[0]), items[1].as_str()), (Some("2.50"), Some("\u{e9}")));
    assert_eq!((items.len(), items[2].kind(), items[3].kind()), (4, Kind::Object, Kind::Array));
    assert_eq!(doc.root().as_array().unwrap().iter().nth(2).unwrap().to_value().kind(), Kind::Number);
}
