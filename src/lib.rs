//! Strict RFC 8259 JSON that keeps member order, duplicate keys and every digit of a number.
//!
//! ```
//! use jstrict::{Document, Error, Value, json};
//!
//! // A document is read-only, and it knows the location of every value.
//! let doc = Document::parse(r#"{"id": "a7", "total": 10.50, "status": "open"}"#)?;
//! let id: &str = doc.read_required("id")?;
//! assert_eq!(id, "a7");
//!
//! // A value can be changed. Members you don't touch stay as they were.
//! let mut order = Value::from(&doc);
//! *order.get_required_mut("status")? = "paid".into();
//! assert_eq!(
//!     order.to_string(),
//!     r#"{"id":"a7","total":10.50,"status":"paid"}"#
//! );
//!
//! // Two values are equal if their JSON means the same, whatever the member order and the spelling of numbers.
//! assert_eq!(order, json!({"status": "paid", "total": 10.5, "id": "a7"}));
//! # Ok::<(), Error>(())
//! ```
//!
//! # Which type to use
//!
//! | Type | Use it for |
//! | --- | --- |
//! | [`Document`] | reading a text: it's read-only, and it knows the line and column of every value |
//! | [`Value`] | changing JSON, or building it with [`json!`] or from Rust types |
//! | [`ValueRef`] | code that reads either of the two |
//! | [`Number`] | a number with every digit of its text, which is only rounded if you ask for it |
//! | [`RawValue`] | JSON that you check once and pass on exactly as written |
//! | [`Reader`] | checking, counting or finding something in a text, one [`Token`] at a time |
//! | your own types | `from_str`, `to_string` and `to_writer`, with the `serde` feature |
//!
//! # Reading
//!
//! [`read_required`](ValueRef::read_required) and [`read_optional`](ValueRef::read_optional) read a member of an object
//! into a Rust type, or return an error that says what's wrong and where. Every error converts into [`Error`], so you
//! can use `?` throughout. There are other ways to read, and [`ValueRef`] shows them all: `get_required` and
//! `get_optional` return the JSON itself, you can `match` on its [`View`], and the `as_` methods return an `Option`.
//! [`pointer`](ValueRef::pointer) follows a path such as `/server/port`.
//!
//! ```
//! use jstrict::{Error, ParseOptions};
//!
//! /// What we refuse in a text from outside.
//! const REQUEST: ParseOptions = ParseOptions::new().reject_duplicate_keys().max_depth(64);
//!
//! fn port(text: &str) -> Result<u16, Error> {
//!     let doc = REQUEST.parse_document(text)?;
//!     Ok(doc.get_required("server")?.read_required("port")?)
//! }
//!
//! assert_eq!(port(r#"{"server": {"port": 8080}}"#)?, 8080);
//! if let Err(error) = port("{\n  \"server\": {\"port\": 80800}\n}") {
//!     assert_eq!(
//!         error.to_string(),
//!         "expected a number that fits u16, found 80800 at line 2, column 22"
//!     );
//! }
//! # Ok::<(), Error>(())
//! ```
//!
//! An error knows the line and column of what's wrong, and [`Location::path_in`] gives you its path as a JSON Pointer:
//!
//! ```
//! use jstrict::Document;
//!
//! let body = r#"{"server": {"port": 80800}}"#;
//! let doc = Document::parse(body)?;
//! let port = doc
//!     .get_required("server")
//!     .and_then(|server| server.read_required::<u16>("port"));
//! let path = port
//!     .err()
//!     .and_then(|error| error.location())
//!     .map(|at| at.path_in(body));
//! assert_eq!(path.as_deref(), Some("/server/port"));
//! # Ok::<(), jstrict::ParseError>(())
//! ```
//!
//! [`walk`](ValueRef::walk) visits every value inside another one, whatever its shape and depth, without recursion. The
//! iterator knows the path of the value it returned last:
//!
//! ```
//! use jstrict::Document;
//!
//! let doc = Document::parse(r#"{"links": [{"href": "https://example.org"}, 7]}"#)?;
//! let mut walk = doc.walk();
//! if walk.any(|value| value.as_str().is_some()) {
//!     assert_eq!(walk.path(), "/links/0/href");
//! }
//! # Ok::<(), jstrict::ParseError>(())
//! ```
//!
//! An object can repeat a key, because RFC 8259 section 4 only recommends that keys are unique. That's why there's no
//! plain `get`. The name of each lookup says what it does with a duplicate key, and [`Object`] has a table of them.
//!
//! # Writing
//!
//! `to_string` and `{}` write compact JSON, and `{:#}` indents it. Pass a [`Format`] to [`format`](ValueRef::format)
//! for another layout, and use `write_to` for an `io::Write`. [`canonical::to_string`] writes the text you'd sign or
//! hash. [`quoted`] writes a single string, in case you're putting JSON together yourself. With the `serde` feature,
//! `to_string`, `to_vec`, `append_to_vec` and `to_writer` write your own types, with no [`Value`] in between.
//!
//! ```
//! use jstrict::{Format, json, quoted};
//!
//! const TABS: Format = Format::pretty().indent_tabs(1);
//!
//! let order = json!({"id": "a7", "total": 10.50});
//! assert_eq!(order.to_string(), r#"{"id":"a7","total":10.50}"#);
//! assert_eq!(format!("{order:#}"), "{\n  \"id\": \"a7\",\n  \"total\": 10.50\n}");
//! assert_eq!(order.format(&TABS).to_string(), "{\n\t\"id\": \"a7\",\n\t\"total\": 10.50\n}");
//! assert_eq!(quoted("the \"roof\"").to_string(), r#""the \"roof\"""#);
//! ```
//!
//! # What you can rely on
//!
//! - It accepts nothing outside the grammar of RFC 8259. It accepts everything inside it up to 4 GiB, except an escape
//!   for half of a surrogate pair, which a Rust string can't hold. [`ParseOptions`] can also refuse duplicate keys,
//!   deep nesting and too many values.
//! - It never loses data silently. If an operation can lose something, it returns an `Option` or a `Result`, or its
//!   name says so, as with [`Number::to_f64_rounded`], or its docs do, as with [`Object::insert`].
//! - No text makes it panic or overflow the stack, however deeply it's nested. Only a type of your own that contains
//!   itself is read recursively, so it needs a limit. serde has one of 128 levels. For your own `TryFrom`, set one with
//!   [`ParseOptions::max_depth`].
//! - `==` is the equality of RFC 6902 section 4.6 and JSON Schema. [`Value::is_identical`] also compares member order
//!   and the spelling of numbers.
//! - [`canonical::to_string`] writes the RFC 8785 form for signatures and hashes. It rounds a number with more digits
//!   than a double can hold, because the RFC does.
//!
//! The crate is `no_std` and needs an allocator.
//!
//! # Features
//!
//! - `std` (on by default) adds everything that needs the standard library, such as writing to an `io::Write`.
//! - `serde` adds `Serialize` and `Deserialize` for the crate's types, and the functions that read and write your own
//!   types. It needs serde 1.0.230 or later.
//!
//! # Through serde
//!
//! `from_str` and `from_slice` read a type from a text. `to_string` and `to_vec` write one, `append_to_vec` adds its
//! text to the end of a vector, and `to_writer` sends it to an `io::Write`. `from_value` reads a type from a
//! [`Document`] or a [`Value`], which its strings can borrow from, and `to_value` builds a [`Value`]. A [`RawValue`]
//! field keeps the text of its value, and `to_raw_value` writes a type into one.
//!
//! The docs of `from_value` explain how numbers are read, and those of [`Value`] how JSON converts to other formats.
//! `Rounded` is for JSON whose numbers may be rounded on the way. To refuse duplicate keys or deep nesting, parse with
//! [`ParseOptions`] and pass the document to `from_value`.
//!
//! serde recurses, so a type or another format can nest at most 128 levels. Between a [`Value`] and a document there's
//! no limit.
#![no_std]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[doc(hidden)]
pub mod __private;
mod block;
pub mod canonical;
mod compare;
mod document;
mod error;
mod index;
mod inline_text;
pub mod iter;
mod json;
mod kind;
mod location;
mod memory;
mod merge_patch;
mod message;
mod number;
mod once;
mod parse;
mod pointer;
mod raw_value;
mod raw_view;
mod redacted;
mod same_text;
mod scan;
#[cfg(feature = "serde")]
mod serde;
mod shape_error;
mod span;
mod value;
mod value_ref;
mod write;

#[cfg(all(feature = "serde", feature = "std"))]
pub use crate::serde::to_writer;
#[cfg(feature = "serde")]
pub use crate::serde::{
    Deserializer,
    Rounded,
    SerializeArray,
    SerializeObject,
    Serializer,
    append_to_vec,
    from_slice,
    from_slice_seed,
    from_str,
    from_str_seed,
    from_value,
    to_raw_value,
    to_string,
    to_value,
    to_vec,
};
pub use crate::{
    canonical::error::{CanonicalError, CanonicalErrorKind},
    document::Document,
    error::{Error, ErrorKind},
    kind::Kind,
    location::Location,
    number::{InvalidNumber, NonFinite, Number, NumberBuf, NumberParts},
    parse::{ParseError, ParseErrorKind, ParseOptions, Reader, Token},
    raw_value::RawValue,
    raw_view::RawView,
    redacted::Redacted,
    shape_error::{ShapeError, ShapeErrorKind},
    span::Span,
    value::{Array, Object, Str, Value},
    value_ref::{ArrayRef, Member, ObjectRef, ValueRef, View},
    write::{Format, Formatted, Quoted, quoted},
};

/// The examples of the README, compiled and run as doc tests. Some of them read your own types, so they need `serde`.
#[cfg(all(doctest, feature = "serde"))]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
