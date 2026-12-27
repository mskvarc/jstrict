//! A text reads into a type in the same way from a document and from a value, and as `serde_json` reads it. A type has the
//! text of the value that it turns into.
//!
//! The two crates differ in a few known cases. Each type here asks for its parts by their types, so whatever
//! `serde_json` reads into one of them, jstrict reads too, except for a text that is not JSON by RFC 8259.
#![no_main]

use std::{collections::BTreeMap, fmt::Debug};

use jstrict::{Document, NumberBuf, Object, RawValue, Value, from_value, to_string, to_value};
use libfuzzer_sys::fuzz_target;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// A type with a part of each kind.
#[derive(Serialize, Deserialize, Debug, Default, PartialEq)]
#[serde(default)]
struct Model {
    /// An integer.
    a: i64,
    /// A float.
    b: Option<f64>,
    /// A string and an array.
    c: Vec<String>,
    /// An enum.
    d: Vec<Variant>,
    /// An object.
    e: BTreeMap<u8, Model>,
}

/// An enum with a variant of each kind.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Variant {
    /// One without content.
    A,
    /// One with a value.
    B(bool),
    /// One with an array.
    C(u8, f32),
    /// One with an object.
    D {
        /// A character.
        a: char,
    },
}

/// A type that serde reads through a buffer.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Flat {
    /// A member with a type.
    a: Option<Value>,
    /// Every other one.
    #[serde(flatten)]
    rest: Object,
}

/// What `T` is, when it is read from `doc` and from its value, and after it was written.
fn read<T: Serialize + DeserializeOwned + Debug + PartialEq>(doc: &Document) -> Option<T> {
    let read = from_value::<T>(doc).map_err(|error| {
        assert!(error.location().is_some());
        format!("{error:#}")
    });
    let from_a_value = from_value::<T>(&Value::from(doc)).map_err(|error| error.to_string());
    assert_eq!(read, from_a_value);
    let read = read.ok()?;
    let written = to_string(&read);
    assert_eq!(written, to_value(&read).map(|value| value.to_string()));
    let written = written.unwrap_or_default();
    assert_eq!(jstrict::from_str::<T>(&written).as_ref(), Ok(&read), "{written}");
    Some(read)
}

/// Reads `T` from `doc`, and checks that it has whatever `serde_json` reads from it.
fn compare<T: Serialize + DeserializeOwned + Debug + PartialEq>(doc: &Document) {
    let ours = read::<T>(doc);
    if let Ok(theirs) = serde_json::from_str::<T>(doc.source()) {
        assert_eq!(ours, Some(theirs));
    }
}

/// Checks that a raw value takes `text` if a document does, and keeps it as it stands.
fn check_raw(text: &[u8]) {
    let doc = Document::parse(text);
    let raw = RawValue::parse_bytes(text);
    if let Ok(text) = str::from_utf8(text) {
        assert_eq!(
            RawValue::parse(text).map(RawValue::as_str),
            raw.as_ref().map(|raw| raw.as_str()).map_err(Clone::clone)
        );
    }
    assert_eq!(
        raw.as_ref().map(|raw| raw.as_str()).map_err(Clone::clone),
        doc.as_ref().map(|doc| doc.root().source().unwrap_or_default()).map_err(Clone::clone)
    );
    if let Ok(raw) = raw {
        assert_eq!(to_string(raw).as_deref(), Ok(raw.as_str()));
        assert_eq!(to_value(raw).ok(), Value::parse(text).ok());
    }
}

fuzz_target!(|text: &[u8]| {
    check_raw(text);
    let Ok(doc) = Document::parse(text) else { return };
    let value = Value::from(&doc);
    let compact = value.to_string();
    for same in [from_value::<Value>(&doc), from_value::<Value>(&value), to_value(&doc), to_value(&value)] {
        assert_eq!(same.map(|same| same.to_string()).as_ref(), Ok(&compact));
    }
    compare::<Model>(&doc);
    compare::<Vec<Variant>>(&doc);
    compare::<Vec<i128>>(&doc);
    compare::<BTreeMap<String, f32>>(&doc);
    read::<Flat>(&doc);
    read::<Vec<NumberBuf>>(&doc);
});
