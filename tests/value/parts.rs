//! What an array, an object and a string give besides their own methods: iterators over their parts, and the slices behind
//! them.

use std::fmt::Debug;

use jstrict::{Array, Document, Object, ObjectRef, Str, Value, json};

/// Takes everything out of an iterator, which has to know at each step how much is left, and to end for good.
fn taken<I: ExactSizeIterator>(mut parts: I) -> Vec<I::Item> {
    let mut taken = Vec::new();
    for left in (0..parts.len()).rev() {
        taken.extend(parts.next());
        assert_eq!((parts.len(), parts.size_hint()), (left, (left, Some(left))));
    }
    assert!(parts.next().is_none() && parts.next().is_none());
    taken
}

/// How an iterator is shown before and after its first part is gone.
fn shown<I: Iterator + Debug>(mut parts: I) -> [String; 2] {
    let before = format!("{parts:?}");
    assert!(parts.next().is_some());
    [before, format!("{parts:?}")]
}

#[test]
fn an_array_gives_its_items_away_in_order_from_both_ends() {
    let array = Array::from([json!(1), json!("a"), json!([2]), json!(null)]);
    assert_eq!(taken(array.clone().into_iter()), array.to_vec());
    let mut items = array.clone().into_iter();
    assert_eq!((items.next(), items.next_back(), items.len()), (Some(json!(1)), Some(json!(null)), 2));
    assert_eq!(items.clone().collect::<Array>().to_string(), r#"["a",[2]]"#);
    assert_eq!((items.next_back(), items.next(), items.next_back()), (Some(json!([2])), Some(json!("a")), None));
    assert_eq!(shown(array.into_iter()), [r#"[1, "a", [2], null]"#, r#"["a", [2], null]"#]);
}

#[test]
fn an_object_gives_its_members_away_in_order_from_both_ends() {
    let mut object = Object::from([("a", json!(1)), ("b", json!(2)), ("a", json!(3))]);
    let members = [("a", 1), ("b", 2), ("a", 3)].map(|(key, value)| (Str::from(key), Value::from(value)));
    assert_eq!(taken(object.clone().into_iter()), members);
    let mut left = object.clone().into_iter();
    assert_eq!(
        (left.next_back(), left.next(), left.len()),
        (Some(members[2].clone()), Some(members[0].clone()), 1)
    );
    for shown in [shown(object.clone().into_iter()), shown(object.iter_mut())] {
        assert!(shown[0].contains("\"b\"") && shown[0].contains('1') && shown[0].contains('3'), "{shown:?}");
        assert!(shown[1].contains("\"b\"") && !shown[1].contains('1') && shown[1].contains('3'), "{shown:?}");
    }
    assert_eq!(taken(object.iter_mut()).len(), 3);
}

/// How many values a key has is not known beforehand, but how many there can be is.
#[test]
fn the_values_of_a_key_are_at_least_one_and_no_more_than_the_members_behind_it() {
    for others in [0, 200] {
        let mut object: Object = (0..others).map(|number| (format!("other {number}"), 0)).collect();
        for number in 1..=3 {
            object.push("a", number);
        }
        object.push("b", 4);
        let document = Document::parse(object.to_string()).unwrap();
        let mut values = object.get_all("a");
        let mut read = [ObjectRef::from(&object), document.root().as_object().unwrap()].map(|object| object.get_all("a"));
        for left in [4, 3, 2] {
            assert_eq!(
                (values.size_hint(), read.each_ref().map(Iterator::size_hint)),
                ((1, Some(left)), [(1, Some(left)); 2])
            );
            let expected = (5 - left).to_string();
            assert_eq!(values.next().map(ToString::to_string).as_ref(), Some(&expected));
            assert!(
                read.iter_mut()
                    .all(|values| values.next().map(|value| value.to_string()).as_ref() == Some(&expected))
            );
        }
        assert_eq!((values.size_hint(), read.map(|values| values.size_hint())), ((0, Some(0)), [(0, Some(0)); 2]));
        assert_eq!((values.next(), object.get_all("c").size_hint()), (None, (0, Some(0))));
        assert_eq!(shown(object.get_all("a")), ["[1, 2, 3]", "[2, 3]"]);
    }
}

#[test]
fn an_array_and_a_string_are_the_slices_behind_them() {
    let mut array = Array::from([3, 1, 2]);
    let items: &[Value] = array.as_ref();
    assert_eq!(items, [json!(3), json!(1), json!(2)]);
    let items: &mut [Value] = array.as_mut();
    items.swap(0, 2);
    assert_eq!(array.to_string(), "[2,1,3]");
    for text in ["", "short", "a text that is too long to be stored in place"] {
        let string = Str::from(text);
        assert_eq!((AsRef::<str>::as_ref(&string), AsRef::<[u8]>::as_ref(&string)), (text, text.as_bytes()));
    }
}
