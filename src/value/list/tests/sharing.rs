//! When a list stays in its block, and when it leaves it.

use crate::{
    block::Block,
    value::{
        Object,
        Value,
        list::{
            Form,
            tests::{items, text},
        },
    },
};

/// The block that the parts of an array lie in, and whether they own something.
fn form(value: &Value) -> Option<(Block, bool)> {
    match value.as_array().unwrap().list().form() {
        Form::Frozen(block) => Some((block, false)),
        Form::Thawed(block) => Some((block, true)),
        Form::Heap(_) => None,
    }
}

#[test]
fn a_list_thaws_where_it_is_unless_a_copy_refers_to_it() {
    let mut value = Value::parse(text(2)).unwrap();
    let (block, _) = form(&value).unwrap();
    let place = value.as_array().unwrap().as_ptr();
    items(&mut value).reverse();
    assert_eq!((form(&value), value.as_array().unwrap().as_ptr()), (Some((block, true)), place));

    let mut value = Value::parse(text(2)).unwrap();
    let copy = value.clone();
    assert_eq!(copy.as_array().unwrap().as_ptr(), value.as_array().unwrap().as_ptr());
    items(&mut value)[0] = Value::Null;
    assert_eq!(form(&value), None);
    assert_eq!(copy, Value::parse(text(2)).unwrap());
    // What is inside is still shared.
    assert_eq!(value.as_array().unwrap()[1], copy.as_array().unwrap()[1]);
}

/// Without this, a program that keeps a small part of each large text would keep all of them.
#[test]
fn a_small_part_does_not_keep_a_large_block() {
    let mut value = Value::parse(text(if cfg!(miri) { 80 } else { 1_000 })).unwrap();
    let (block, _) = form(&value).unwrap();
    let copy = value.as_array().unwrap()[1].clone();
    let taken = items(&mut value)[2].take();
    let removed = items(&mut value).remove(3);
    let popped = items(&mut value).pop().unwrap();
    let out = value.as_array().unwrap().clone().into_iter().next().unwrap();
    for part in [copy, taken, removed, popped, out] {
        let object: Object = part.try_into().unwrap();
        assert!(!matches!(object.list().form(), Form::Frozen(other) | Form::Thawed(other) if other == block));
        assert_eq!(object.len(), 3);
        for (key, value) in object {
            assert!(key.text().block().is_none_or(|other| other != block));
            assert!(
                value
                    .as_array()
                    .is_none_or(|array| !matches!(array.list().form(), Form::Frozen(other) if other == block))
            );
        }
    }
}
