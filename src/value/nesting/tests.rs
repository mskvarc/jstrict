//! Tests of values that nest deeper than a stack.

use crate::{
    number::Number,
    value::{Array, Object, Value},
};

/// More levels than a stack has room for with a call for each. The main thread has 8 MiB at most, and a test 2 MiB.
const LEVELS: usize = if cfg!(miri) { 100 } else { 1_000_000 };

/// Puts a value into an array, with one more value beside it.
fn in_array(value: Value) -> Value {
    Array::from([value, Value::from("beside")]).into()
}

/// Puts a value into an object, with one more value beside it.
fn in_object(value: Value) -> Value {
    Object::from([("beside", Value::Null), ("inner", value)]).into()
}

/// Puts a value between two others that have more than one level too.
fn between(value: Value) -> Value {
    let deep = || Value::from(Array::from([Array::from([1])]));
    Array::from([deep(), value, deep()]).into()
}

/// Puts a value in front of enough others that the object has an index.
fn in_large_object(value: Value) -> Value {
    let others = (0..60).map(|_| ("other", Value::from(Array::from([1]))));
    Value::from([("inner", value)].into_iter().chain(others).collect::<Object>())
}

/// What makes the even and the odd levels of a nested value.
type Shape = [fn(Value) -> Value; 2];

/// Arrays alone, objects alone, and both by turns.
const SHAPES: [Shape; 3] = [[in_array, in_array], [in_object, in_object], [in_array, in_object]];

/// A value with `LEVELS` containers around it.
fn nested([even, odd]: Shape) -> Value {
    (0..LEVELS).fold(Value::from("innermost"), |value, level| if level % 2 == 0 { even(value) } else { odd(value) })
}

/// The levels of a value of `nested` down to the innermost one.
fn levels(value: &Value) -> usize {
    let (mut value, mut levels) = (value, 0);
    loop {
        let inner = match value {
            Value::Array(array) => array.first(),
            Value::Object(object) => object.get_last("inner"),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
        };
        let Some(inner) = inner else {
            assert_eq!(value.as_str(), Some("innermost"));
            return levels;
        };
        (value, levels) = (inner, levels + 1);
    }
}

#[test]
fn a_million_levels_are_copied_and_dropped() {
    for shape in SHAPES {
        let value = nested(shape);
        let copy = value.clone();
        assert_eq!(levels(&value), LEVELS);
        drop(value);
        assert_eq!(levels(&copy), LEVELS);
    }
}

#[test]
fn a_million_levels_are_dropped_by_every_way_out_of_a_container() {
    let mut array = Array::from([nested([in_array, in_array])]);
    array.truncate(0);
    array.push(nested([in_object, in_object]));
    array.clear();
    array.push(nested([in_array, in_object]));
    drop(array.into_iter());

    let mut object = Object::from([("a", nested([in_array, in_array])), ("a", nested([in_object, in_object]))]);
    object.insert("a", 1);
    object.push("b", nested([in_array, in_object]));
    object.retain(|key, _| key == "a");
    object.push("c", nested([in_array, in_array]));
    drop(object.into_iter());
}

/// A container inside waits in several places here: the first one, the last one, and between others that are deep.
#[test]
fn a_drop_goes_through_every_part() {
    let levels = LEVELS / 50;
    let shapes: [Shape; 4] = [
        [between, between],
        [between, in_object],
        [in_large_object, between],
        [in_large_object, in_array],
    ];
    for [even, odd] in shapes {
        let value = (0..levels).fold(Value::Null, |value, level| if level % 2 == 0 { even(value) } else { odd(value) });
        drop(Array::from([value.clone(), Value::from(true), value]));
    }
}

#[test]
fn a_copy_has_every_value_in_its_place_and_is_independent() {
    let inner = Object::from([("deep", Value::from(Array::from(["x", "y"]))), ("empty", Array::new().into())]);
    let mut value = Array::from([Value::from(inner), true.into(), Object::new().into(), 7.into(), Array::from([1, 2]).into()]);
    let copy = value.clone();
    value.clear();

    assert_eq!(copy.len(), 5);
    let inner = copy.first().and_then(Value::as_object);
    let deep = inner.and_then(|inner| inner.get_last("deep")).and_then(Value::as_array);
    assert!(deep.is_some_and(|deep| deep.iter().filter_map(Value::as_str).eq(["x", "y"])));
    assert_eq!(
        inner
            .and_then(|inner| inner.get_last("empty"))
            .and_then(Value::as_array)
            .map(|empty| empty.len()),
        Some(0)
    );
    assert_eq!(copy.get(1).and_then(Value::as_bool), Some(true));
    assert_eq!(copy.get(2).and_then(Value::as_object).map(Object::len), Some(0));
    assert_eq!(copy.get(3).and_then(Value::as_number).map(Number::as_str), Some("7"));
    let last = copy.last().and_then(Value::as_array);
    assert!(last.is_some_and(|last| last.iter().filter_map(Value::as_number).map(Number::as_str).eq(["1", "2"])));
}
