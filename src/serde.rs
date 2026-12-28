//! Reads and writes your own types as JSON, through serde.
//!
//! `serializer` turns any type into a [`Value`], `text` writes any type as JSON, and `serialize` writes the types of
//! the crate into any format. `deserializer` turns a value or a document into any type, and `deserialize` reads the
//! types of the crate from any format. `error` lets serde make an [`Error`], and `map_error` has what a type can do
//! wrong with a map.
//!
//! If both sides are jstrict, numbers and containers keep their text. `recognition` finds out whether the other side is
//! jstrict, and `json_text` is how the text gets across. `buffer` gets the text of a number through a buffer of serde,
//! in both directions, and `raw_value` is for a type that keeps the text of any value. `plain_number` is what any other
//! format gets for a number, and `rounded` is for a type that lets it have the nearest one. `depth` counts the levels wherever serde goes through them one by one, and `capacity`
//! limits what a type can ask for in advance.

mod buffer;
mod capacity;
mod depth;
mod deserialize;
mod deserializer;
mod error;
mod json_text;
mod map_error;
mod plain_number;
mod raw_value;
mod recognition;
mod rounded;
mod serialize;
mod serializer;
mod text;

pub use crate::serde::{
    deserializer::Deserializer,
    rounded::Rounded,
    serializer::{SerializeArray, SerializeObject, Serializer},
};

use crate::{document::Document, error::Error, raw_value::RawValue, value::Value, value_ref::ValueRef};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::marker::PhantomData;
use serde_core::{Deserialize, Serialize, de::DeserializeOwned};
#[cfg(feature = "std")]
use std::io;

/// Reads a type from a JSON text.
///
/// For a [`Value`] or a [`Document`], use its own `parse`. [`from_value`] explains how numbers are read.
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Config {
///     host: String,
///     port: u16,
/// }
///
/// let text = "{\n  \"host\": \"localhost\",\n  \"port\": 8080\n}";
/// let config: Config = jstrict::from_str(text)?;
/// assert_eq!((config.host.as_str(), config.port), ("localhost", 8080));
///
/// let wrong = text.replace("8080", "\"http\"");
/// if let Err(error) = jstrict::from_str::<Config>(&wrong) {
///     if let Some(at) = error.location() {
///         let line = format!("config.json:{}:{}: {error:#}", at.line(), at.column());
///         assert!(line.starts_with("config.json:3:11: "));
///     }
/// }
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// A type that borrows its strings takes two steps, because it borrows from the document:
///
/// ```
/// use jstrict::{Document, from_value};
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Order<'a> {
///     id: &'a str,
/// }
///
/// let doc = Document::parse(r#"{"id": "a7"}"#)?;
/// let order: Order = from_value(&doc)?;
/// assert_eq!(order.id, "a7");
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The text isn't JSON, or it doesn't fit the type. Either way the error has the location in the text. If your type
/// reads JSON out of a JSON string, pass on `format!("{error:#}")`, so that the message ends up with one location and
/// not two.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    from_slice(text.as_bytes())
}

/// Reads a type from the bytes of a JSON text, as [`from_str`] does.
///
/// ```
/// let body: &[u8] = b"[1, 2, 3]";
/// let ids: Vec<u32> = jstrict::from_slice(body)?;
/// assert_eq!(ids, [1, 2, 3]);
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The text isn't JSON, or it doesn't fit the type. Either way the error has the location in the text.
#[doc(alias = "from_reader")]
pub fn from_slice<T: DeserializeOwned>(text: &[u8]) -> Result<T, Error> {
    from_value(&Document::parse(text)?)
}

/// Reads a type from a document or a value. The type can borrow its strings from there.
///
/// ```
/// use jstrict::ParseOptions;
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Order<'a> {
///     id: &'a str,
///     quantity: u32,
/// }
///
/// let body = r#"{"id": "a7", "quantity": 2}"#;
/// let body = ParseOptions::new()
///     .reject_duplicate_keys()
///     .parse_document(body)?;
/// let order: Order = jstrict::from_value(&body)?;
/// assert_eq!((order.id, order.quantity), ("a7", 2));
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Numbers
///
/// A [`NumberBuf`](crate::NumberBuf) or [`Value`] field keeps the text of a number, and so does [`to_value`]. A
/// [`RawValue`](crate::RawValue) keeps the text of any value. An integer type accepts any number in its range, however
/// it's written, so a `u64` takes `1e3`. If a field is an `f64` or an `f32`, you've asked for a float, so it gets the
/// nearest one. A number past the range is an error.
///
/// Nothing else is rounded. A type that accepts anything, such as `serde_json::Value`, gets an integer or an `f64` that
/// represents the same number. If there isn't one, the call fails. [`Deserializer::rounded`] gives such a type the
/// nearest `f64` instead.
///
/// # Fields that serde buffers
///
/// serde reads some things into a buffer first: a field with `#[serde(flatten)]`, an untagged enum, an internally
/// tagged one, and an adjacently tagged one whose content comes before its tag. Whatever reads from the buffer can't
/// tell jstrict what it wants, so a few things are different there:
///
/// - A [`NumberBuf`](crate::NumberBuf) and a [`Value`] get the value of a number and not its text, so `1.50` arrives as
///   `1.5`.
/// - An `f64` refuses a number that it can't hold exactly, such as `0.10000000000000001`, unless you ask for the nearest
///   one with [`Deserializer::rounded`].
/// - An `f32` is rounded from the `f64`, and **a number past its range becomes infinity**.
/// - An integer type refuses `1.0` and `1e3`.
/// - A [`Value`] can have at most 128 levels. Everywhere else, there's no limit.
/// - An error has the location of the whole buffered value.
///
/// The buffer can't hold a number that neither an `f64` nor a 64-bit integer represents. With the serde releases that
/// jstrict knows, such a number still reaches a [`NumberBuf`](crate::NumberBuf) or a [`Value`] with every digit. **This
/// depends on the serde release, and it isn't promised.** If it doesn't work, you get an error and never a different
/// value. If it does, there's a side effect for types of other crates that accept anything, such as `ciborium::Value`
/// and `ron::Value`: they get a map with the text of the number and the keys null, `false` and `0`, and no error.
///
/// # Errors
///
/// The value doesn't fit the type. If the value is part of a document, the error has its location. The name of a
/// missing or unknown field is only in the message. If you need the kind and the key as well, read with
/// [`ValueRef::read_required`], which returns a [`ShapeError`](crate::ShapeError).
pub fn from_value<'a, T: Deserialize<'a>>(value: impl Into<ValueRef<'a>>) -> Result<T, Error> {
    Deserializer::new(value).feed(PhantomData)
}

/// Writes a type as compact JSON.
///
/// You get the same text as from [`to_value`]`(value)?.to_string()`, without building a [`Value`] of the whole type
/// first. The one exception is a [`RawValue`](crate::RawValue) in the type, which is written as it is, with its
/// whitespace and escapes.
///
/// The length of the text isn't known in advance. So a short text can take a few hundred bytes of memory, and a long
/// one twice its length. If you keep the text around, [`shrink_to_fit`](String::shrink_to_fit) frees the rest.
///
/// A [`Value`] and a [`Document`] have their own `to_string` from `Display`, which can't fail.
///
/// For indented JSON, use `format!("{:#}", to_value(&value)?)`.
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Point {
///     x: i32,
///     y: i32,
/// }
///
/// assert_eq!(
///     jstrict::to_string(&Point { x: 1, y: -2 })?,
///     r#"{"x":1,"y":-2}"#
/// );
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The type holds something that JSON can't, as [`to_value`] explains.
#[doc(alias = "to_string_pretty")]
pub fn to_string<T: ?Sized + Serialize>(value: &T) -> Result<String, Error> {
    text::string(value)
}

/// Writes a type as compact JSON and keeps the text as a [`RawValue`], which knows that it's JSON.
///
/// It saves the check that you'd need to make one out of the text of [`to_string`]. Use it for a part of a message that
/// you write once and send many times, inside of other types.
///
/// ```
/// use jstrict::RawValue;
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Message<'a> {
///     to: &'a str,
///     body: &'a RawValue,
/// }
///
/// let body = jstrict::to_raw_value(&["a long", "list"])?;
/// for to in ["ann", "bob"] {
///     let message = jstrict::to_string(&Message { to, body: &body })?;
///     assert_eq!(
///         message,
///         format!(r#"{{"to":"{to}","body":["a long","list"]}}"#)
///     );
/// }
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The type holds something that JSON can't, as [`to_value`] explains.
pub fn to_raw_value<T: ?Sized + Serialize>(value: &T) -> Result<Box<RawValue>, Error> {
    to_string(value).map(|text| RawValue::from_box(text.into()))
}

/// Writes a type as compact JSON in UTF-8, as [`to_string`] does. The vector can have just as much memory to spare.
///
/// ```
/// let body: Vec<u8> = jstrict::to_vec(&["a", "b"])?;
/// assert_eq!(body, br#"["a","b"]"#);
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The type holds something that JSON can't, as [`to_value`] explains.
pub fn to_vec<T: ?Sized + Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    let mut text = Vec::new();
    append_to_vec(&mut text, value)?;
    Ok(text)
}

/// Appends a type as compact JSON to what's already in `out`, with the same text as [`to_vec`].
///
/// Use it to put a text together from several parts, or to reuse one vector for many texts.
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Reading {
///     id: u32,
///     value: f64,
/// }
///
/// let mut lines = Vec::new();
/// for reading in [
///     Reading { id: 1, value: 0.5 },
///     Reading { id: 2, value: 21.0 },
/// ] {
///     jstrict::append_to_vec(&mut lines, &reading)?;
///     lines.push(b'\n');
/// }
/// assert_eq!(
///     lines,
///     b"{\"id\":1,\"value\":0.5}\n{\"id\":2,\"value\":21}\n"
/// );
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The type holds something that JSON can't, as [`to_value`] explains. In that case `out` is back to what it was
/// before.
pub fn append_to_vec<T: ?Sized + Serialize>(out: &mut Vec<u8>, value: &T) -> Result<(), Error> {
    text::append(out, value)
}

/// Writes a type as compact JSON to a file or a socket, with the same text as [`to_vec`].
///
/// It writes in pieces of about 64 KiB, so `out` doesn't need a buffer, and a long text doesn't take much memory. A
/// string longer than that goes out in one piece. There's no line feed at the end. Pass `&mut out` if you want to write
/// more afterwards.
///
/// It doesn't flush `out`. If `out` has a buffer, such as a `BufWriter` for many short texts, pass it as `&mut out` and
/// flush it yourself. If you let it drop here instead, you won't see an error from its last bytes.
///
/// ```no_run
/// use std::{collections::BTreeMap, fs::File};
///
/// let ports = BTreeMap::from([("http", 80), ("https", 443)]);
/// jstrict::to_writer(File::create("ports.json")?, &ports)?;
/// # Ok::<(), std::io::Error>(())
/// ```
///
/// If you have too many records to keep in memory at once, you can create them while they're written. Call
/// `collect_seq` with an iterator in a type of your own. The iterator doesn't have to know its length:
///
/// ```
/// use serde::{Serialize, Serializer};
///
/// #[derive(Serialize)]
/// struct Reading {
///     id: u32,
///     value: f64,
/// }
///
/// /// Creates each reading right before it's written.
/// struct Export {
///     count: u32,
/// }
///
/// impl Serialize for Export {
///     fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
///         let readings = (0..self.count).map(|id| Reading { id, value: 21.5 });
///         serializer.collect_seq(readings)
///     }
/// }
///
/// let mut out = Vec::new();
/// jstrict::to_writer(&mut out, &Export { count: 2 })?;
/// assert_eq!(out, br#"[{"id":0,"value":21.5},{"id":1,"value":21.5}]"#);
/// # Ok::<(), std::io::Error>(())
/// ```
///
/// To write a value or a document, also with another layout, use [`Value::write_to`] and [`ValueRef::write_to`].
///
/// # Errors
///
/// - The first error that `write_all` of `out` returns, unchanged.
/// - An error of the kind [`InvalidData`](std::io::ErrorKind::InvalidData) if the type holds something that JSON can't,
///   as [`to_value`] explains. It has the [`Error`] inside, so you can tell it from an error of `out` with the same
///   kind. It doesn't say which part of the type is the problem.
///
/// **Part of the text may already be written by then.** Only if the type fails within the first 64 KiB is nothing
/// written. If you need to stop a text that gets too long, use an `out` that only accepts a certain length.
///
/// ```
/// use jstrict::{Error, ErrorKind};
///
/// let written = jstrict::to_writer(Vec::new(), &[0.5, f64::NAN]);
/// let error = written.map_err(|error| error.downcast::<Error>());
/// assert!(matches!(error, Err(Ok(error)) if error.kind() == ErrorKind::NonFinite));
/// ```
#[cfg(feature = "std")]
pub fn to_writer<T: ?Sized + Serialize>(out: impl io::Write, value: &T) -> io::Result<()> {
    text::stream(out, value)
}

/// Turns a type into a value.
///
/// For a [`Document`] or a part of one, use `Value::from`.
///
/// Every member that the type writes is kept, even if it writes a key twice. Bytes become an array of numbers, and a
/// key that's a number or a boolean becomes its text.
///
/// The number and raw value types of `serde_json` and sonic-rs hold JSON text, and they keep every digit.
///
/// ```
/// use jstrict::json;
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// enum Shape {
///     Circle { radius: u32 },
/// }
///
/// let shape = jstrict::to_value(&Shape::Circle { radius: 2 })?;
/// assert_eq!(shape, json!({"Circle": {"radius": 2}}));
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The type holds something that JSON can't:
///
/// - NaN or an infinity, which is an error of the kind [`NonFinite`](crate::ErrorKind::NonFinite)
/// - a key that is null, an array or an object
/// - text from a `Display` that fails. serde on its own would panic there
/// - more than 128 levels of nesting. A value of this crate inside the type can have any number of levels
/// - a struct whose name starts with `$`, which is how some crates talk to a serializer that isn't jstrict. The dates
///   of toml and the types of bson are such structs. To write them another way, use an attribute such as
///   `#[serde(serialize_with = "...")]`
///
/// An error from a `Serialize` impl has the kind [`Serde`](crate::ErrorKind::Serde) and the message of the impl.
pub fn to_value<T: ?Sized + Serialize>(value: &T) -> Result<Value, Error> {
    value.serialize(Serializer::new())
}
