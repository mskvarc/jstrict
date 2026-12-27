//! The text of a type behind what the vector of a caller has.

use std::{
    iter,
    panic::{AssertUnwindSafe, catch_unwind},
};

use jstrict::{ErrorKind, append_to_vec, to_vec};
use serde::{Serialize, Serializer};

/// A type that ends the program in the middle of its text.
struct Panics;

impl Serialize for Panics {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        panic!("this type cannot be written")
    }
}

/// Vectors with nothing in them, with no room left, with room for a part of the next text, and with room for all of it.
fn vectors() -> impl Iterator<Item = Vec<u8>> {
    let with = |text: &[u8], room| {
        let mut vector = Vec::with_capacity(text.len() + room);
        vector.extend_from_slice(text);
        vector
    };
    let long = vec![b'x'; 5_000];
    iter::once(Vec::new()).chain(
        [0, 1, 30, 10_000]
            .into_iter()
            .flat_map(move |room| [with(b"", room), with(b"before", room), with(&long, room)]),
    )
}

#[test]
fn a_text_stands_behind_what_the_vector_had() {
    let value = (vec!["a string with more than sixteen bytes"; 100], 1.5, "\n");
    let text = to_vec(&value).unwrap();
    for mut vector in vectors() {
        let expected = [&*vector, &*text, b",", &*text].concat();
        append_to_vec(&mut vector, &value).unwrap();
        vector.push(b',');
        append_to_vec(&mut vector, &value).unwrap();
        assert!(vector == expected);
    }
}

#[test]
fn a_vector_has_what_it_had_after_an_error_and_after_a_panic() {
    let long = "x".repeat(5_000);
    for mut vector in vectors() {
        let before = vector.clone();
        let error = append_to_vec(&mut vector, &(&long, f64::NAN)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NonFinite);
        assert!(vector == before);
        let caught = catch_unwind(AssertUnwindSafe(|| append_to_vec(&mut vector, &(&long, Panics))));
        assert!(caught.is_err() && vector == before);
        append_to_vec(&mut vector, &1).unwrap();
        assert!(vector == [&*before, b"1"].concat());
    }
}

#[test]
fn a_vector_with_room_for_the_text_keeps_its_place() {
    let mut vector = Vec::with_capacity(4_100);
    let place = vector.as_ptr();
    for _ in 0..100 {
        append_to_vec(&mut vector, &["a string with more than sixteen bytes"]).unwrap();
    }
    assert_eq!((vector.len(), vector.as_ptr()), (4_100, place));
}
