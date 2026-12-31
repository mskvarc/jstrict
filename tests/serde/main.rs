//! JSON to and from the types of a program and other formats, from outside the crate.
//!
//! `writing` and `reading` have a type for each case of serde's data model. `attributes` has the attributes of serde that
//! change how data flows, and `buffers` those that make it go through a buffer. `vectors` and `outputs` have where a text
//! goes, and `through_a_value` compares the text of a type with that of the value it turns into. `places` looks at the line,
//! the column and the message of errors, and `own_deserializer` at those of a deserializer that a program has written.
//!
//! `numbers` follows the text of a number between types of the crate, and `formats` its value into six other formats.
//! `raw_values` has the type of the crate that keeps the text of a value, and `raw_types` those of `serde_json` and sonic-rs.
//! `properties` has random values, `recognition` types and wrappers that ask whether a format is human readable, `wrappers`
//! those that change what goes through them, `panics` types that catch the panic of a part, and `depth` values with more
//! levels than the stack has room for. `seeds` reads texts with a seed in place of a type.
//!
//! The comparison with `serde_json` is the package in `tests/serde-json/`.

mod attributes;
mod buffers;
mod depth;
mod formats;
mod numbers;
#[cfg(feature = "std")]
mod outputs;
mod own_deserializer;
mod panics;
mod places;
mod properties;
mod raw_types;
mod raw_values;
mod reading;
mod recognition;
mod rounded;
mod seeds;
mod through_a_value;
mod vectors;
mod without_a_document;
mod wrappers;
mod writing;

use std::{fmt::Debug, thread};

use jstrict::{Document, ErrorKind, Value, from_slice, from_str, from_value};
use serde::de::DeserializeOwned;

/// A decimal with more digits than an `f64` can tell apart.
const LONG: &str = "3.14159265358979323846264338327950288";

/// The value of a text.
fn parse(text: &str) -> Value {
    Value::parse(text).unwrap()
}

/// A value of `levels` arrays and objects inside of each other in turn.
fn nested(levels: usize) -> Value {
    let open: String = ["[", r#"{"a":"#].iter().copied().cycle().take(levels).collect();
    let close: String = ["]", "}"].iter().copied().cycle().take(levels).collect::<Vec<_>>().into_iter().rev().collect();
    parse(&format!("{open}1.50{close}"))
}

/// Runs `test` on a stack of 2 MiB, which is what a thread gets, whatever `RUST_MIN_STACK` says.
fn on_the_stack_of_a_thread(test: impl FnOnce() + Send + 'static) {
    thread::Builder::new().stack_size(2 << 20).spawn(test).unwrap().join().unwrap();
}

/// What each way of reading `text` gives, which has to be the same: a type, or the message of an error.
fn read_every_way<T: DeserializeOwned + Debug + PartialEq>(text: &str) -> Result<T, String> {
    let doc = Document::parse(text).unwrap();
    let results = [from_str(text), from_slice(text.as_bytes()), from_value(&doc), from_value(&Value::from(&doc))];
    let [first, second, third, fourth] = results.map(|result: Result<T, _>| {
        result.map_err(|error| {
            assert_eq!(error.kind(), ErrorKind::Serde);
            format!("{error:#}")
        })
    });
    assert_eq!((&first, &first, &first), (&second, &third, &fourth), "{text}");
    first
}

/// The type that `text` holds.
fn read<T: DeserializeOwned + Debug + PartialEq>(text: &str) -> T {
    read_every_way(text).unwrap()
}

/// The message with which `text` is refused for the type.
fn refused<T: DeserializeOwned + Debug + PartialEq>(text: &str) -> String {
    read_every_way::<T>(text).expect_err(text)
}
