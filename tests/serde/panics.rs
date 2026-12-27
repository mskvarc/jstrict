//! Types that catch the panic of a part and go on without it.

use std::{
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[cfg(feature = "std")]
use jstrict::{Error, ErrorKind, to_writer};
use serde::{
    Serialize,
    Serializer,
    ser::{SerializeMap, SerializeSeq, SerializeStruct},
};
#[cfg(feature = "std")]
use std::io;

use crate::through_a_value::text;

/// A type that writes the beginning of an object, with this text in it, and panics behind a key.
struct Panics<'a>(&'a str);

impl Serialize for Panics<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("a", self.0)?;
        map.serialize_key("b")?;
        panic!("this type cannot be written")
    }
}

/// Calls `write`, which panics, and goes on.
fn caught<T>(write: impl FnOnce() -> T) {
    assert!(catch_unwind(AssertUnwindSafe(write)).is_err());
}

/// The number 0, a part that panics, and the number 2, each time in another container.
enum Careless<'a> {
    Items(Panics<'a>),
    Fields(Panics<'a>),
    Values(Panics<'a>),
    Keys(Panics<'a>),
}

impl Serialize for Careless<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Careless::Items(part) => {
                let mut array = serializer.serialize_seq(None)?;
                array.serialize_element(&0)?;
                caught(|| array.serialize_element(part));
                array.serialize_element(&2)?;
                array.end()
            }
            Careless::Fields(part) => {
                let mut fields = serializer.serialize_struct("Struct", 3)?;
                fields.serialize_field("x", &0)?;
                caught(|| fields.serialize_field("y", part));
                fields.serialize_field("z", &2)?;
                fields.end()
            }
            Careless::Values(part) => {
                let mut map = serializer.serialize_map(None)?;
                map.serialize_entry("x", &0)?;
                caught(|| map.serialize_entry("y", part));
                map.serialize_entry("z", &2)?;
                map.end()
            }
            Careless::Keys(part) => {
                let mut map = serializer.serialize_map(None)?;
                map.serialize_entry("x", &0)?;
                caught(|| map.serialize_key(part));
                map.serialize_entry("z", &2)?;
                map.end()
            }
        }
    }
}

/// A key whose first characters are written before it panics.
struct HalfAKey;

impl fmt::Display for HalfAKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("half")?;
        panic!("this key cannot be written")
    }
}

/// A map without the member whose key panics.
struct WithoutTheKey;

impl Serialize for WithoutTheKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("x", &0)?;
        caught(|| map.serialize_key(&Displayed(HalfAKey)));
        map.serialize_entry("z", &2)?;
        map.end()
    }
}

/// A type that writes itself with `Display`.
struct Displayed<T>(T);

impl<T: fmt::Display> Serialize for Displayed<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

#[test]
fn a_part_that_panics_leaves_nothing_of_itself() {
    let long = "x".repeat(10_000);
    for within in ["", &long] {
        assert_eq!(text(&Careless::Items(Panics(within))), "[0,2]");
        assert_eq!(text(&Careless::Fields(Panics(within))), r#"{"x":0,"z":2}"#);
        assert_eq!(text(&Careless::Values(Panics(within))), r#"{"x":0,"z":2}"#);
        assert_eq!(text(&Careless::Keys(Panics(within))), r#"{"x":0,"z":2}"#);
        assert_eq!(text(&[(Careless::Items(Panics(within)), 3)]), "[[[0,2],3]]");
    }
    assert_eq!(text(&WithoutTheKey), r#"{"x":0,"z":2}"#);
}

/// A struct without the field whose key panics.
#[cfg(target_pointer_width = "32")]
struct WithoutTheField;

#[cfg(target_pointer_width = "32")]
impl Serialize for WithoutTheField {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_struct("Struct", 3)?;
        fields.serialize_field("x", &0)?;
        caught(|| fields.serialize_field("a key that is longer than the room which is left", &1));
        fields.serialize_field("z", &2)?;
        fields.end()
    }
}

/// A vector that grows gets twice its room, and with 32 bits none can have twice this much.
#[cfg(target_pointer_width = "32")]
#[test]
fn a_field_whose_key_finds_no_room_leaves_nothing_of_itself() {
    let mut text = vec![0; (1 << 30) + 20];
    text.truncate(1 << 30);
    jstrict::append_to_vec(&mut text, &WithoutTheField).unwrap();
    assert_eq!(&text[1 << 30..], br#"{"x":0,"z":2}"#);
}

/// An array that catches the panics of its items.
#[cfg(feature = "std")]
struct Catching<'a>(&'a [String]);

#[cfg(feature = "std")]
impl Serialize for Catching<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut array = serializer.serialize_seq(None)?;
        for item in self.0 {
            catch_unwind(AssertUnwindSafe(|| array.serialize_element(item))).unwrap_or(Ok(()))?;
        }
        array.end()
    }
}

/// An output that takes a part of the first piece and panics, and takes everything afterwards.
#[cfg(feature = "std")]
struct PanicsOnce(Vec<u8>);

#[cfg(feature = "std")]
impl io::Write for PanicsOnce {
    fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
        let is_first = self.0.is_empty();
        let taken = if is_first { 10_000 } else { piece.len() };
        self.0.extend_from_slice(&piece[..taken]);
        assert!(!is_first, "this output cannot go on");
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Nobody knows how much of the piece the output has.
#[cfg(feature = "std")]
#[test]
fn an_output_that_panics_gets_nothing_more_and_the_text_is_an_error() {
    let items = ["x".repeat(70_000), "y".into(), "z".repeat(70_000)];
    for items in [&items[..1], &items[..2], &items] {
        let mut out = PanicsOnce(Vec::new());
        let written = to_writer(&mut out, &Catching(items));
        assert_eq!(out.0.len(), 10_000);
        let error = written.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.downcast::<Error>().unwrap().kind(), ErrorKind::Serde);
    }
}

/// The output has the beginning of the part by then.
#[cfg(feature = "std")]
#[test]
fn a_long_part_that_panics_is_an_error_of_a_writer() {
    let long = "x".repeat(200_000);
    let error = to_writer(io::sink(), &Careless::Items(Panics(&long))).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    let error: Error = error.downcast().unwrap();
    assert_eq!((error.kind(), error.to_string().contains("panicked")), (ErrorKind::Serde, true));
}
