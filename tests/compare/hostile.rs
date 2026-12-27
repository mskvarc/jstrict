//! Values that somebody chose to be slow or deep.

use std::{
    thread,
    time::{Duration, Instant},
};

use jstrict::{Document, Value};

use crate::have_one_hash;

/// So many levels or members that a quadratic step would take minutes, and trying each pairing longer than anybody waits.
const MANY: usize = 100_000;

/// The stack of the thread that compares, which has no room for a call for each level.
const STACK: usize = 128 * 1024;

/// Compares a value and a document of two texts, both ways round and by their hashes, and checks the answer.
fn check(left: &str, right: &str, expected: bool) {
    let start = Instant::now();
    let left = (Value::parse(left).unwrap(), Document::parse(left).unwrap());
    let right = (Value::parse(right).unwrap(), Document::parse(right).unwrap());
    thread::scope(|scope| {
        let compare = || {
            assert_eq!((left.0 == right.0, right.1 == left.1, left.0 == right.1), (expected, expected, expected));
            assert_eq!(have_one_hash(&left.0, &right.1), expected);
            assert!(left.0.is_identical(&left.1) && left.0 == left.1);
            assert!(expected || !left.0.is_identical(&right.0));
            assert!(right.0 == right.1 && right.1.root().is_identical(&right.0));
        };
        let thread = thread::Builder::new().stack_size(STACK);
        thread.spawn_scoped(scope, compare).unwrap().join().unwrap();
    });
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
}

/// `text` with `before` and `after` around it on every level.
fn nested(before: &str, text: &str, after: &str) -> String {
    [&before.repeat(MANY), text, &after.repeat(MANY)].concat()
}

/// An object with `MANY` members.
fn object(member: impl Fn(usize) -> String) -> String {
    let members: Vec<_> = (0..MANY).map(member).collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn objects_that_repeat_a_key_on_every_level_are_compared_once() {
    let same = nested(r#"{"a":0,"a":"#, "1", "}");
    check(&same, &nested(r#"{"a":"#, "1", r#","a":0}"#), true);
    check(&same, &nested(r#"{"a":0,"a":"#, "2", "}"), false);
    check(&same, &nested(r#"{"a":"#, "2", r#","a":0}"#), false);
    // Members that look alike down to the innermost level, so that every pairing has to be tried.
    let half = MANY / 2;
    let twins = |leaf: &str| [&r#"{"a":[],"a":["#.repeat(half), leaf, &"]}".repeat(half)].concat();
    check(&twins("1"), &twins("2"), false);
}

/// Each of these gives a comparison many places at which it has to try other pairings, inside or beside each other.
#[test]
fn many_objects_that_repeat_a_key_cost_no_more_than_their_size() {
    let after = |first: &str, second: &str, leaf: &str| nested(r#"{"x":"#, leaf, &format!(",\"a\":{first},\"a\":{second}}}"));
    check(&after("1", "2", "0"), &after("2", "1", "0"), true);
    check(&after("1", "2", "0"), &after("2", "1", "3"), false);
    // Below as many levels, and as the values of as many other members.
    let deep = |object: &str| nested("[", &vec![object; MANY].join(","), "]");
    check(&deep(r#"{"a":1,"a":2}"#), &deep(r#"{"a":2,"a":1}"#), true);
    let wide = |value: &str| object(|number| format!("\"{number}\":{value}"));
    check(&wide(r#"{"a":1,"a":2}"#), &wide(r#"{"a":2,"a":1}"#), true);
}

#[test]
fn deep_values_are_compared() {
    check(&nested("[", "1", "]"), &nested("[", "1.0", "]"), true);
    check(&nested("[", "1", "]"), &nested("[", "2", "]"), false);
    check(&nested(r#"{"a":"#, "1", r#","b":0}"#), &nested(r#"{"b":0,"a":"#, "1", "}"), true);
    check(&nested(r#"{"a":"#, "1", r#","b":0}"#), &nested(r#"{"b":0,"a":"#, "2", "}"), false);
}

#[test]
fn large_objects_are_compared() {
    let forward = object(|number| format!("\"{number}\":{number}"));
    check(&forward, &object(|number| format!("\"{0}\":{0}", MANY - 1 - number)), true);
    check(&forward, &object(|number| format!("\"{0}\":{0}", MANY - number)), false);
}

#[test]
fn many_equal_keys_are_paired() {
    let forward = object(|number| format!("\"a\":{number}"));
    check(&forward, &object(|number| format!("\"a\":{}", MANY - 1 - number)), true);
    check(&forward, &object(|number| format!("\"a\":{}", MANY - number)), false);
    check(
        &object(|number| format!("\"a\":{}", number % 2)),
        &object(|number| format!("\"a\":{}", number / (MANY / 2))),
        true,
    );
    // As many of each value, but one.
    check(
        &object(|number| format!("\"a\":{}", number % 2)),
        &object(|number| format!("\"a\":{}", number.min(1))),
        false,
    );
}
