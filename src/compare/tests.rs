//! The walks of `==` one by one, which nobody outside can call, by hand and on random pairs.

#[cfg(not(miri))]
mod random;

use crate::{
    compare::{
        classes,
        lockstep::{Rule, are_same},
    },
    value::Value,
    value_ref::{ValueRef, View},
};
use alloc::{vec, vec::Vec};

/// The number of values in a value, with itself.
fn size(value: ValueRef<'_>) -> usize {
    let mut open = vec![value];
    let mut size = 0;
    while let Some(value) = open.pop() {
        size += 1;
        match value.view() {
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) => {}
            View::Array(items) => open.extend(items),
            View::Object(object) => open.extend(object.iter().map(|(_, value)| value)),
        }
    }
    size
}

/// The answer of the walk, and the sizes of the objects that it hands over.
fn walk(left: ValueRef<'_>, right: ValueRef<'_>) -> (bool, Vec<usize>) {
    let mut handed = Vec::new();
    let answer = are_same(left, right, Rule::Meaning, |left, right| {
        handed.push(size(left));
        classes::are_equal(left, right)
    });
    (answer, handed)
}

/// What the walk says of two texts, after a check that the classes alone say the same, whichever side comes first.
fn compare(left: &str, right: &str) -> (bool, Vec<usize>) {
    let (left, right) = (Value::parse(left).unwrap(), Value::parse(right).unwrap());
    let (left, right) = (ValueRef::from(&left), ValueRef::from(&right));
    let are_equal = classes::are_equal(left, right);
    assert_eq!(classes::are_equal(right, left), are_equal, "{left} == {right}");
    assert_eq!(walk(right, left).0, are_equal, "{right} == {left}");
    let (answer, handed) = walk(left, right);
    assert_eq!(answer, are_equal, "{left} == {right}");
    (answer, handed)
}

#[test]
fn only_objects_that_repeat_a_key_and_could_be_paired_otherwise_are_handed_over() {
    let pairs: [(&str, &str, bool, &[usize]); 16] = [
        (r#"{"a":[1,{"b":2,"c":3}],"d":{}}"#, r#"{"d":{},"a":[1.0,{"c":3,"b":2}]}"#, true, &[]),
        (r#"{"a":1,"b":0,"a":2}"#, r#"{"a":1,"b":0,"a":2}"#, true, &[]),
        (r#"{"a":1,"b":2,"c":2}"#, r#"{"a":1,"c":2,"c":2}"#, false, &[]),
        (r#"{"a":1,"b":2,"c":2}"#, r#"{"a":1,"d":2,"c":2}"#, false, &[]),
        (r#"{"":1,"":1}"#, r#"{"":1,"":1,"":1}"#, false, &[]),
        (r#"[{"a":1,"a":1},{"b":1}]"#, r#"[{"a":1,"a":1},{"b":2}]"#, false, &[]),
        // A key that only one side repeats.
        (r#"{"a":1,"a":1,"b":2}"#, r#"{"a":1,"b":2,"c":1}"#, false, &[]),
        (r#"{"a":1,"b":2,"b":2}"#, r#"{"b":2,"a":1,"c":2}"#, false, &[]),
        // A difference in a member with a key of its own, beside others with a key that repeats.
        (r#"{"a":1,"a":2,"b":[3,4]}"#, r#"{"a":1,"a":2,"b":[3,5]}"#, false, &[]),
        (r#"[{"b":{"c":3},"a":1,"a":2}]"#, r#"[{"b":{"d":3},"a":2,"a":1}]"#, false, &[]),
        // Another pairing is right, or could be.
        (r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#, true, &[3]),
        (r#"{"a":1,"a":2}"#, r#"{"a":1,"a":3}"#, false, &[3]),
        (r#"{"b":0,"a":1,"a":2}"#, r#"{"a":1,"a":2,"b":0}"#, true, &[4]),
        (r#"{"a":[{"b":1}],"a":0}"#, r#"{"a":[{"b":2}],"a":0}"#, false, &[5]),
        // The walk goes on behind the objects, into the next ones and out of the ones around them.
        (
            r#"[{"c":{"a":1,"a":2},"d":3},{"a":3,"a":4},5]"#,
            r#"[{"d":3,"c":{"a":2,"a":1}},{"a":4,"a":3},5]"#,
            true,
            &[3, 3],
        ),
        (r#"[{"a":1,"a":2},{"b":1}]"#, r#"[{"a":2,"a":1},{"b":2}]"#, false, &[3]),
    ];
    for (left, right, expected, handed) in pairs {
        assert_eq!(compare(left, right), (expected, handed.to_vec()), "{left} == {right}");
    }
}

/// An object that is handed over holds every other one inside it, so none of them is handed over again.
#[test]
fn nested_objects_that_repeat_a_key_are_handed_over_once() {
    let nested = |before: &str, after: &str| [&before.repeat(50), "0", &after.repeat(50)].concat();
    let left = nested(r#"{"x":"#, r#","a":1,"a":2}"#);
    assert_eq!(compare(&left, &nested(r#"{"x":"#, r#","a":2,"a":1}"#)), (true, vec![151]));
    assert_eq!(compare(&left, &nested(r#"{"a":2,"a":1,"x":"#, "}")), (true, vec![151]));
    let array = |object: &str| ["[", &[object; 50].join(","), "]"].concat();
    let (answer, handed) = compare(&array(r#"{"a":1,"a":2}"#), &array(r#"{"a":2,"a":1}"#));
    assert_eq!((answer, handed), (true, vec![3; 50]));
}

/// The hash of an object is a sum, so members that cancel each other out or that trade places would show here.
#[test]
fn the_classes_count_every_member() {
    for (left, right) in [
        (r#"{"a":1,"a":1,"a":2}"#, r#"{"a":1,"a":2,"a":2}"#),
        (r#"{"a":1,"a":1}"#, r#"{"b":1,"b":1}"#),
        (r#"{"a":{"a":1},"a":{}}"#, r#"{"a":{},"a":{"a":2}}"#),
        ("[{},[]]", "[[],{}]"),
        ("[[],[[]]]", "[[[]],[]]"),
        (r#"{"a":[]}"#, r#"[["a"]]"#),
    ] {
        assert!(!compare(left, right).0, "{left} == {right}");
        assert_ne!(Value::parse(left).unwrap(), Value::parse(right).unwrap());
    }
}
