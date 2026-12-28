//! Values that are built part by part, against the same ones built from the inside out.

use crate::{
    Document,
    inline_text::Text,
    kind::Container,
    value::{
        Array,
        Object,
        Value,
        builder::{Room, ValueBuilder},
    },
};
use alloc::{format, string::String, vec::Vec};

#[test]
fn each_part_goes_into_the_container_that_is_open() {
    // {"a": [true, [], {"b": null}, "x"], "c": {}, "a": false}
    let mut room = Room::new();
    let mut builder = ValueBuilder::for_text(b"", &mut room);
    builder.open(Container::Object, 0).unwrap();
    builder.key(Text::Alone("a"), 0).unwrap();
    builder.open(Container::Array, 0).unwrap();
    builder.bool(true, 0).unwrap();
    builder.open(Container::Array, 0).unwrap();
    builder.close(0).unwrap();
    builder.open(Container::Object, 0).unwrap();
    builder.key(Text::Alone("b"), 0).unwrap();
    builder.null(0).unwrap();
    builder.close(0).unwrap();
    builder.string(Text::Alone("x"), 0).unwrap();
    builder.close(0).unwrap();
    builder.key(Text::Alone("c"), 0).unwrap();
    builder.open(Container::Object, 0).unwrap();
    builder.close(0).unwrap();
    builder.key(Text::Alone("a"), 0).unwrap();
    builder.bool(false, 0).unwrap();
    builder.close(0).unwrap();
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
    let mut room = Room::new();
    let mut builder = ValueBuilder::for_text(b"", &mut room);
    builder.string(Text::Alone("a"), 0).unwrap();
    assert_eq!(builder.finish().and_then(|value| value.as_str().map(|text| text == "a")), Some(true));
    assert!(ValueBuilder::for_text(b"", &mut Room::new()).finish().is_none());
}

/// What a container needs is known when it ends.
#[test]
fn a_container_has_room_for_its_parts_and_no_more() {
    for count in [1, 3, 5, 100, 256, 257, 1000] {
        let mut room = Room::new();
        let mut builder = ValueBuilder::for_text(b"", &mut room);
        builder.open(Container::Array, 0).unwrap();
        (0..count).try_for_each(|_| builder.number(Text::Alone("7"), 0)).unwrap();
        builder.close(0).unwrap();
        let items = Vec::from(Array::try_from(builder.finish().unwrap()).unwrap());
        assert_eq!((items.len(), items.capacity()), (count, count));
    }
}

/// A list that has a piece of its block to itself moves with the piece while it grows, and when what is behind it goes back.
#[test]
fn a_list_that_moves_with_its_piece_stays_whole() {
    let items = |count: usize| Vec::from_iter((0..count).map(|_| "7")).join(",");
    let members = |count: usize| Vec::from_iter((0..count).map(|number| format!(r#""{number}":7"#))).join(",");
    let spaces = |count: usize| String::from_iter((0..count).map(|_| ' '));
    for text in [
        // The start asks for little memory, and the rest needs much more.
        format!("[7,{}{}]", spaces(600), items(150)),
        format!("{{{}{}}}", spaces(600), members(60)),
        // The start asks for much more than the rest needs. An object of this size has a place for an index behind its members.
        format!("[[{}{}],null]", items(300), spaces(600)),
        format!("{{{}{}}}", members(60), spaces(600)),
        // Something else is in the first piece, so the list moves with a later one.
        format!("[[7],{}[{}]]", spaces(600), items(300)),
        format!("[[{}],[{}{}],null]", items(300), items(400), spaces(2_400)),
    ] {
        let document = Document::parse(&text).unwrap();
        let mut value = Value::parse(&text).unwrap();
        assert_eq!(value, document, "{text:.20}");
        let copy = value.clone();
        value.sort_all_keys();
        if let Some(array) = value.as_array_mut() {
            array.push(Value::Null);
            assert_eq!(array.len(), copy.as_array().unwrap().len() + 1);
        }
        drop(value);
        assert_eq!(copy, document, "{text:.20}");
    }
}
