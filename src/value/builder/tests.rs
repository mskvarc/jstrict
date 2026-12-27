//! Values that are built part by part, against the same ones built from the inside out.

use crate::value::{Array, Object, Value, builder::ValueBuilder};
use alloc::vec::Vec;

#[test]
fn each_part_goes_into_the_container_that_is_open() {
    // {"a": [true, [], {"b": null}, "x"], "c": {}, "a": false}
    let mut builder = ValueBuilder::new(0);
    builder.open_object().unwrap();
    builder.key("a".into()).unwrap();
    builder.open_array().unwrap();
    builder.value(true.into()).unwrap();
    builder.open_array().unwrap();
    builder.close().unwrap();
    builder.open_object().unwrap();
    builder.key("b".into()).unwrap();
    builder.value(Value::Null).unwrap();
    builder.close().unwrap();
    builder.value("x".into()).unwrap();
    builder.close().unwrap();
    builder.key("c".into()).unwrap();
    builder.open_object().unwrap();
    builder.close().unwrap();
    builder.key("a".into()).unwrap();
    builder.value(false.into()).unwrap();
    builder.close().unwrap();
    let value = builder.finish().unwrap();

    let object = value.as_object().unwrap();
    assert!(object.keys().eq(["a", "c", "a"]));
    let mut values = object.values();
    let items = values.next().and_then(Value::as_array).unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].as_bool(), Some(true));
    assert_eq!(items[1].as_array().map(|items| items.len()), Some(0));
    assert_eq!(items[2].as_object().map(|object| object.contains_key("b")), Some(true));
    assert_eq!(items[3].as_str(), Some("x"));
    assert_eq!(values.next().and_then(Value::as_object).map(Object::len), Some(0));
    assert_eq!(values.next().and_then(Value::as_bool), Some(false));
    assert!(values.next().is_none());
}

#[test]
fn a_value_that_is_no_container_is_the_whole_value() {
    let mut builder = ValueBuilder::new(0);
    builder.value("a".into()).unwrap();
    assert_eq!(builder.finish().and_then(|value| value.as_str().map(|text| text == "a")), Some(true));
    assert!(ValueBuilder::new(0).finish().is_none());
}

/// What a container needs is known when it ends.
#[test]
fn a_container_has_room_for_its_parts_and_no_more() {
    for count in [1, 3, 5, 100, 256, 257, 1000] {
        let mut builder = ValueBuilder::new(0);
        builder.open_array().unwrap();
        (0..count).try_for_each(|number| builder.value(number.into())).unwrap();
        builder.close().unwrap();
        let items = Vec::from(Array::try_from(builder.finish().unwrap()).unwrap());
        assert_eq!((items.len(), items.capacity()), (count, count));
    }
}
