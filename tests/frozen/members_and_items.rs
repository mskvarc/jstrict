//! What an object does with its members and an array with its items, apart from the lookups.

use jstrict::{Array, Document, Object, ShapeErrorKind, Span, Value, ValueRef, json};

/// The object of a text.
fn object(text: &str) -> Object {
    Value::parse(text).unwrap().try_into().unwrap()
}

#[test]
fn members_keep_their_order_and_duplicate_keys_stay() {
    let text = r#"{"b":1,"a":2,"b":3,"":4}"#;
    let mut pushed = Object::new();
    for (key, value) in [("b", 1), ("a", 2), ("b", 3), ("", 4)] {
        pushed.push(key, value);
    }
    for mut object in [object(text), pushed] {
        assert_eq!((object.to_string().as_str(), object.len()), (text, 4));
        assert!(object.keys().eq(["b", "a", "b", ""]));
        assert!(object.values().eq(&[json!(1), json!(2), json!(3), json!(4)]));
        assert!(object.iter().map(|(key, value)| format!("{key}{value}")).eq(["b1", "a2", "b3", "4"]));
        assert!(object.iter_mut().map(|(key, value)| format!("{key}{value}")).eq(["b1", "a2", "b3", "4"]));
        assert!(object.into_iter().map(|(key, value)| format!("{key}{value}")).eq(["b1", "a2", "b3", "4"]));
    }
    let document = Document::parse(text).unwrap();
    let object = document.root().as_object().unwrap();
    assert_eq!(object.len(), 4);
    assert!(object.iter().map(|(key, value)| format!("{key}{value}")).eq(["b1", "a2", "b3", "4"]));
    assert!(object.keys().eq(["b", "a", "b", ""]));
    assert!(object.values().eq([json!(1), json!(2), json!(3), json!(4)].iter().map(ValueRef::from)));
    assert!(
        object
            .members()
            .map(|member| format!("{}{}", member.key(), member.value()))
            .eq(["b1", "a2", "b3", "4"])
    );
}

#[test]
fn insert_leaves_one_member_at_the_first_place() {
    let mut object = object(r#"{"a":1,"b":2,"a":3,"c":4,"a":5}"#);
    assert_eq!(object.insert("a", 6), Some(json!(5)));
    assert_eq!(object.to_string(), r#"{"a":6,"b":2,"c":4}"#);
    assert_eq!(object.insert("b", 7), Some(json!(2)));
    assert_eq!(object.insert("d", 8), None);
    assert_eq!(object.to_string(), r#"{"a":6,"b":7,"c":4,"d":8}"#);
}

#[test]
fn every_pair_is_kept_by_the_methods_that_add() {
    let pairs = [("a", 1), ("b", 2), ("a", 3)];
    let mut object = Object::from(pairs);
    assert_eq!(object.to_string(), r#"{"a":1,"b":2,"a":3}"#);
    assert_eq!(pairs.into_iter().collect::<Object>().to_string(), r#"{"a":1,"b":2,"a":3}"#);
    object.push("b", 4);
    object.insert_at(0, "b", 5);
    object.insert_at(2, "a", 6);
    object.insert_at(6, "a", 7);
    assert_eq!(object.to_string(), r#"{"b":5,"a":1,"a":6,"b":2,"a":3,"b":4,"a":7}"#);
}

#[test]
fn each_way_to_take_a_member_out_says_what_it_does_with_none_one_and_several() {
    let text = r#"{"a":1,"b":2,"a":3,"c":4,"d":5}"#;
    let mut object = object(text);
    for error in [object.remove_required("a").unwrap_err(), object.remove_optional("a").unwrap_err()] {
        assert_eq!((error.kind(), error.key()), (ShapeErrorKind::DuplicateKey, Some("a")));
    }
    let missing = object.remove_required("e").unwrap_err();
    assert_eq!((missing.kind(), missing.key()), (ShapeErrorKind::MissingKey, Some("e")));
    assert_eq!((object.remove_optional("e"), object.remove_all("e")), (Ok(None), None));
    assert_eq!(object.to_string(), text);
    assert_eq!(object.remove_required("b"), Ok(json!(2)));
    assert_eq!(object.remove_optional("c"), Ok(Some(json!(4))));
    assert_eq!(object.to_string(), r#"{"a":1,"a":3,"d":5}"#);
    assert_eq!(object.remove_all("a"), Some(json!(3)));
    assert_eq!(object.to_string(), r#"{"d":5}"#);
}

#[test]
fn rename_key_changes_keys_at_their_places() {
    let mut object = object(r#"{"a":1,"b":2,"a":3,"c":4}"#);
    assert_eq!(object.rename_key("a", "c"), 2);
    assert_eq!(object.to_string(), r#"{"c":1,"b":2,"c":3,"c":4}"#);
    assert_eq!(object.rename_key("a", "b"), 0);
    assert_eq!(object.to_string(), r#"{"c":1,"b":2,"c":3,"c":4}"#);
}

#[test]
fn retain_goes_through_the_members_once() {
    let mut object = object(r#"{"a":1,"b":2,"a":3,"c":null,"b":4}"#);
    let mut seen = Vec::new();
    object.retain(|key, value| {
        seen.push(format!("{key}{value}"));
        key == "b" || *value == json!(3)
    });
    assert_eq!(seen, ["a1", "b2", "a3", "cnull", "b4"]);
    assert_eq!(object.to_string(), r#"{"b":2,"a":3,"b":4}"#);
}

/// U+FF5E is less than U+1D11E, and its UTF-16 code unit FF5E is more than D834, the first one of U+1D11E.
#[test]
fn sort_keys_goes_by_code_points_and_stays_in_one_object() {
    let mut object = object("{\"\u{1d11e}\":1,\"b\":{\"z\":2,\"y\":3},\"\u{ff5e}\":4,\"ab\":5,\"b\":6,\"a\":7,\"B\":8,\"\":9}");
    object.sort_keys();
    assert_eq!(
        object.to_string(),
        "{\"\":9,\"B\":8,\"a\":7,\"ab\":5,\"b\":{\"z\":2,\"y\":3},\"b\":6,\"\u{ff5e}\":4,\"\u{1d11e}\":1}"
    );
}

#[test]
fn a_walk_gives_every_value_once_with_its_path() {
    let text = r#"{"b":[1,[],{"a/~":null}],"a":"x","b":{}}"#;
    let expected = [
        ("", text),
        ("/b", r#"[1,[],{"a/~":null}]"#),
        ("/b/0", "1"),
        ("/b/1", "[]"),
        ("/b/2", r#"{"a/~":null}"#),
        ("/b/2/a~1~0", "null"),
        ("/a", r#""x""#),
        ("/b", "{}"),
    ];
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    for root in [ValueRef::from(&value), document.root()] {
        let mut walk = root.walk();
        assert_eq!(walk.path(), "");
        for (path, part) in expected {
            let value = walk.next().unwrap();
            assert_eq!((walk.path().as_str(), value.to_string().as_str()), (path, part));
        }
        assert!(walk.next().is_none() && walk.next().is_none());
        assert_eq!(walk.path(), "");
        let mut part = root.walk().nth(1).unwrap().walk();
        assert_eq!((part.by_ref().take(5).count(), part.path().as_str()), (5, "/2/a~1~0"));
    }
    assert_eq!(document.root().walk().last().and_then(ValueRef::span).map(Span::start), Some(37));
    assert!(value.walk().eq(ValueRef::from(&value).walk()) && document.walk().eq(document.root().walk()));
}

#[test]
fn an_array_changes_as_a_vec_does() {
    /// Does the same with an array and with a `Vec`, and compares what comes back and what is left.
    macro_rules! check {
        ($(|$items:ident| $change:expr;)*) => {$({
            let mut array: Array = (0..6).collect();
            let mut vec: Vec<Value> = (0..6).map(Value::from).collect();
            let of_array = { let $items = &mut array; $change };
            let of_vec = { let $items = &mut vec; $change };
            assert_eq!(of_array, of_vec);
            assert_eq!((array.len(), array.is_empty()), (vec.len(), vec.is_empty()));
            assert_eq!(array.into_vec(), vec);
        })*};
    }
    check! {
        |items| items.push(Value::Null);
        |items| items.pop();
        |items| items.insert(0, Value::Null);
        |items| items.insert(6, Value::Null);
        |items| items.remove(1);
        |items| items.swap_remove(1);
        |items| items.swap_remove(5);
        |items| items.truncate(2);
        |items| items.truncate(9);
        |items| items.clear();
        |items| items.reserve(100);
        |items| items.retain(|item| *item != 3);
        |items| items.extend([Value::Null, Value::from("a")]);
        |items| items.reverse();
        |items| (items.first().cloned(), items.get(2).cloned(), items.get(6).cloned());
    }
}

#[test]
fn a_vec_of_what_becomes_a_value_is_an_array() {
    let (tags, rows) = (vec![String::from("a"), String::from("b")], vec![vec![1_u8], vec![], vec![3, 2]]);
    assert_eq!(Value::from(tags).to_string(), r#"["a","b"]"#);
    assert_eq!(json!({"rows": rows}).to_string(), r#"{"rows":[[1],[],[3,2]]}"#);
    let items = vec![json!(1.50), json!({"b": 1, "a": 2}), json!(null)];
    assert_eq!(Value::from(items.clone()).to_string(), r#"[1.50,{"b":1,"a":2},null]"#);
    assert_eq!(Array::from(items.clone()).into_vec(), items);
}

#[test]
fn null_is_the_default_and_what_take_leaves() {
    assert!(Value::default().is_null());
    let mut value = json!([1]);
    assert_eq!(value.take(), json!([1]));
    assert!(value.is_null());
}
