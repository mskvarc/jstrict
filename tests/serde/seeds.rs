//! Texts that are read with a seed, which has to give what it gives for the document of the text.

use std::{cell::Cell, fmt, marker::PhantomData};

use jstrict::{Deserializer as JsonDeserializer, Document, Error, ErrorKind, RawValue, from_slice_seed, from_str, from_str_seed};
use serde::{
    Deserialize,
    Deserializer,
    de::{DeserializeSeed, Error as _, SeqAccess, Visitor},
};

use crate::LONG;

/// Reads a list of parts, refuses a port from `limit` on, and counts how often it is asked to read.
#[derive(Clone, Copy)]
struct Parts<'c> {
    limit: u16,
    asked: &'c Cell<usize>,
}

/// An item of the list, which borrows from the text that is being read.
#[derive(Deserialize)]
struct Part<'a> {
    #[serde(borrow)]
    raw: &'a RawValue,
    port: u16,
}

impl<'de> DeserializeSeed<'de> for Parts<'_> {
    type Value = Vec<(String, u16)>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<(String, u16)>, D::Error> {
        self.asked.set(self.asked.get() + 1);
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Parts<'_> {
    type Value = Vec<(String, u16)>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of parts")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Vec<(String, u16)>, A::Error> {
        let mut parts = Vec::new();
        while let Some(Part { raw, port }) = items.next_element()? {
            if port >= self.limit {
                return Err(A::Error::custom(format_args!("the port {port} is not below {}", self.limit)));
            }
            parts.push((raw.to_string(), port));
        }
        Ok(parts)
    }
}

/// What the parts are in `text`, and how often the seed was asked for them. The document of the text gives the same.
fn read(text: &str) -> (Result<Vec<(String, u16)>, Error>, usize) {
    let (asked, ignored) = (Cell::new(0), Cell::new(0));
    let parts = from_str_seed(text, Parts { limit: 100, asked: &asked });
    let seed = Parts { limit: 100, asked: &ignored };
    assert_eq!(from_slice_seed(text.as_bytes(), seed), parts, "{text}");
    let through = Document::parse(text)
        .map_err(Error::from)
        .and_then(|document| seed.deserialize(JsonDeserializer::new(&document)));
    // The seed itself has no place for an error about the whole value.
    assert_eq!(
        through.map_err(|error| format!("{error:#}")),
        parts.clone().map_err(|error| format!("{error:#}")),
        "{text}"
    );
    (parts, asked.get())
}

#[test]
fn a_seed_that_fits_is_asked_once() {
    let raw = format!(r#"{{ "a\n": {LONG} }}"#);
    let long = "x".repeat(5_000);
    for text in [
        format!(r#" [{{"raw": {raw}, "port": 80}}, {{"port": 1e1, "raw": {raw}}}] "#),
        format!(r#"[{{"raw": {raw}, "port": 80, "note": "{long}"}}, {{"raw": {raw}, "port": 10}}]"#),
    ] {
        assert_eq!(read(&text), (Ok(vec![(raw.clone(), 80), (raw.clone(), 10)]), 1));
    }
}

#[test]
fn an_error_has_its_place_and_the_seed_was_asked_again_for_it() {
    for (text, kind, at, asked) in [
        (r#"[{"raw": 1, "port": "80"}]"#, ErrorKind::Serde, r#""80""#, 2),
        (r#"[{"raw": 1, "port": 1}, {"port": 1}]"#, ErrorKind::Serde, r#"{"port": 1}"#, 2),
        (r#"[{"raw": 1, "port": 100}]"#, ErrorKind::Serde, r#"[{"raw": 1, "port": 100}]"#, 2),
        ("7", ErrorKind::Serde, "7", 2),
        // The fault of the text counts, wherever it is.
        (r#"[{"raw": 1, "port": "80"}, x]"#, ErrorKind::Parse, "x", 1),
        (r#"[{"raw": 1, "port": 80}] 1"#, ErrorKind::Parse, "1", 1),
    ] {
        let (parts, times) = read(text);
        let error = parts.unwrap_err();
        let span = error.location().unwrap().span();
        assert_eq!((error.kind(), text.get(span.range()), times), (kind, Some(at), asked), "{error}");
    }
}

#[test]
fn a_type_is_a_seed_too() {
    for text in ["[1, 2]", "[1, -2]", "[1", ""] {
        assert_eq!(from_str_seed(text, PhantomData::<Vec<u8>>), from_str::<Vec<u8>>(text));
    }
}
