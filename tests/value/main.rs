//! Arrays and objects against plain lists, through every method that reads or changes one.
//!
//! `PROPTEST_CASES` sets the number of random sequences of changes, which is 2,000 without it.

mod array;
mod edits;
mod hostile;
mod object;
mod parts;
mod patches;

use std::env;

use jstrict::{Array, Object, Value, ValueRef, View};
use proptest::prelude::ProptestConfig;

/// How many sequences each model runs.
fn sequences() -> ProptestConfig {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok());
    ProptestConfig::with_cases(cases.unwrap_or(2_000))
}

/// A value that stands for a text. The first letter decides its kind, so that arrays and objects are among the values too,
/// some of them with another one inside.
fn value_of(text: &str) -> Value {
    match text.chars().next() {
        Some('a') => Array::from([text]).into(),
        Some('b') => Object::from([("text", text)]).into(),
        Some('c') => Array::from([Value::from(Object::from([("text", text)])), Value::Null]).into(),
        Some(_) | None => text.into(),
    }
}

/// The text that a value stands for.
fn text_of<'a>(value: impl Into<ValueRef<'a>>) -> &'a str {
    match value.into().view() {
        View::String(text) => text,
        View::Array(items) => text_of(items.iter().next().unwrap()),
        View::Object(object) => text_of(object.get_last("text").unwrap()),
        other @ (View::Null | View::Bool(_) | View::Number(_)) => panic!("{other:?} stands for no text"),
    }
}
