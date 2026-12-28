//! Writes a value or a document as text.
//!
//! `format` has the layouts that a caller can choose, and `whitespace` what goes between two tokens in each of them.
//! `writer` goes through a value, taking it apart by its `representation`. That's either a tree or the `nodes` of a
//! document, where `compact_source` finds the parts whose source is already compact. The containers around the one
//! being written wait in a `stack`. The text is collected in a `buffer`, which goes to the output in large pieces.
//! `text_copy` adds a string that needs no escape, and `escaped_copy` one that does, using what `escape` has for each
//! byte. All of this belongs to a single call, so an output can write JSON itself.

mod buffer;
mod compact_source;
pub(crate) mod escape;
pub(crate) mod escaped_copy;
mod format;
mod nodes;
#[cfg(feature = "std")]
pub(crate) mod output;
mod representation;
mod stack;
pub(crate) mod text_copy;
mod whitespace;
mod writer;

pub(crate) use crate::write::escape::write_quoted;
pub use crate::write::{
    escape::{Quoted, quoted},
    format::{Format, Formatted},
};

#[cfg(feature = "std")]
use crate::write::output::Output;
use crate::{
    document::Document,
    raw_value::RawValue,
    value::{Array, Object, Value},
    value_ref::{ArrayRef, Member, ObjectRef, ValueRef},
};
use alloc::{borrow::ToOwned, boxed::Box, string::String};
use core::fmt;
#[cfg(feature = "std")]
use std::io;

impl<'a> ValueRef<'a> {
    /// Returns the value as compact JSON, which is what `{}` writes.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"tags": [ "a" ]}"#)?;
    /// let tags = doc.get_required("tags")?;
    /// assert_eq!(tags.to_string(), r#"["a"]"#);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    // This takes a reference although `ValueRef` is `Copy`. Otherwise the method of `ToString` would win for a
    // `&ValueRef`.
    #[expect(
        clippy::inherent_to_string_shadow_display,
        reason = "clippy would tell a caller to write `value == text` for `value.to_string() == text`, which asks for a string"
    )]
    #[must_use]
    pub fn to_string(&self) -> String {
        writer::to_text(*self, &Format::compact())
    }

    /// Returns the value in the layout of `format`, for `Display`.
    ///
    /// `{}` already writes the compact layout and `{:#}` the indented one, so you only need this for the others.
    ///
    /// ```
    /// use jstrict::{Document, Format};
    ///
    /// let doc = Document::parse("[1]")?;
    /// let text = doc
    ///     .root()
    ///     .format(&Format::pretty().indent_tabs(1))
    ///     .to_string();
    /// assert_eq!(text, "[\n\t1\n]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn format(self, format: &Format) -> Formatted<'a> {
        Formatted::new(self, format.clone())
    }

    /// Writes the value as UTF-8 to a file, a socket or a `Vec<u8>`, in the layout of `format`.
    ///
    /// It writes in large pieces, so `out` doesn't need a buffer. There's no line feed at the end. Pass `&mut out` if
    /// you want to write more afterwards.
    ///
    /// It doesn't flush `out`. If `out` has a buffer, such as a `BufWriter` for many short values, pass it as `&mut
    /// out` and flush it yourself. If you let it drop here instead, you won't see an error from its last bytes.
    ///
    /// ```
    /// use jstrict::{Document, Format};
    ///
    /// let doc = Document::parse(r#"{"a": [1, 2]}"#)?;
    /// let mut body = Vec::new();
    /// doc.root().write_to(&mut body, &Format::compact())?;
    /// assert_eq!(body, br#"{"a":[1,2]}"#);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first error of `out`. Part of the text may already be written by then.
    #[cfg(feature = "std")]
    pub fn write_to(self, out: impl io::Write, format: &Format) -> io::Result<()> {
        let mut out = Output::new(out);
        let written = writer::write(self, format, &mut out);
        out.finish(written)
    }
}

impl Value {
    /// Returns the value as compact JSON, which is what `{}` writes.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let order = json!({"id": 7, "total": 10.50});
    /// assert_eq!(order.to_string(), r#"{"id":7,"total":10.50}"#);
    /// ```
    #[expect(
        clippy::inherent_to_string_shadow_display,
        reason = "clippy would tell a caller to write `value == text` for `value.to_string() == text`, which asks for a string"
    )]
    #[must_use]
    pub fn to_string(&self) -> String {
        writer::to_text(ValueRef::from(self), &Format::compact())
    }

    /// Returns the value in the layout of `format`, for `Display`.
    ///
    /// `{}` already writes the compact layout and `{:#}` the indented one, so you only need this for the others.
    ///
    /// ```
    /// use jstrict::{Format, json};
    ///
    /// let text = json!([1])
    ///     .format(&Format::pretty().indent_spaces(4))
    ///     .to_string();
    /// assert_eq!(text, "[\n    1\n]");
    /// ```
    #[must_use]
    pub fn format(&self, format: &Format) -> Formatted<'_> {
        ValueRef::from(self).format(format)
    }

    /// Writes the value as UTF-8 to a file, a socket or a `Vec<u8>`, in the layout of `format`.
    ///
    /// It writes in large pieces, so `out` doesn't need a buffer. There's no line feed at the end. Pass `&mut out` if
    /// you want to write more afterwards.
    ///
    /// It doesn't flush `out`. If `out` has a buffer, such as a `BufWriter` for many short values, pass it as `&mut
    /// out` and flush it yourself. If you let it drop here instead, you won't see an error from its last bytes.
    ///
    /// ```no_run
    /// use jstrict::{Format, json};
    /// use std::fs::File;
    ///
    /// let config = json!({"port": 8080});
    /// config.write_to(File::create("config.json")?, &Format::pretty())?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    ///
    /// This writes many values through one buffer, one per line:
    ///
    /// ```
    /// use jstrict::{Format, json};
    /// use std::io::{BufWriter, Write};
    ///
    /// let mut lines = BufWriter::new(Vec::new());
    /// for id in 1..=2 {
    ///     json!({"id": id}).write_to(&mut lines, &Format::compact())?;
    ///     lines.write_all(b"\n")?;
    /// }
    /// lines.flush()?;
    /// assert_eq!(lines.get_ref(), b"{\"id\":1}\n{\"id\":2}\n");
    /// # Ok::<(), std::io::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first error of `out`. Part of the text may already be written by then.
    #[cfg(feature = "std")]
    pub fn write_to(&self, out: impl io::Write, format: &Format) -> io::Result<()> {
        ValueRef::from(self).write_to(out, format)
    }
}

/// Copies a part of a document as it's written there, and writes a part of a [`Value`] as compact JSON.
impl From<ValueRef<'_>> for Box<RawValue> {
    fn from(value: ValueRef<'_>) -> Box<RawValue> {
        match value.raw() {
            Some(raw) => raw.to_owned(),
            None => RawValue::from_box(value.to_string().into_boxed_str()),
        }
    }
}

/// Writes the value as compact JSON.
impl From<&Value> for Box<RawValue> {
    fn from(value: &Value) -> Box<RawValue> {
        ValueRef::from(value).into()
    }
}

impl fmt::Display for Formatted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, format) = self.parts();
        writer::write(value, format, f)
    }
}

/// The layout that the `#` flag of `f` selects.
fn layout(f: &fmt::Formatter<'_>) -> Format {
    if f.alternate() { Format::pretty() } else { Format::compact() }
}

/// `Display` and `Debug` for what converts into a [`ValueRef`]. Both write JSON, compact for `{}` and indented for
/// `{:#}`. Other flags have no effect.
macro_rules! writes_as_json {
    ($($name:ty)*) => {$(
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let format = layout(f);
                fmt::Display::fmt(&ValueRef::from(self).format(&format), f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}

writes_as_json!(Document Value Array Object);

/// `Display` and `Debug` for the references to JSON, which are passed by value. Both write JSON, compact for `{}` and
/// indented for `{:#}`.
macro_rules! references_write_as_json {
    ($($name:ident)*) => {$(
        impl fmt::Display for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let format = layout(f);
                fmt::Display::fmt(&ValueRef::from(*self).format(&format), f)
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}

references_write_as_json!(ValueRef ArrayRef ObjectRef);

impl fmt::Debug for Member<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", quoted(self.key()))?;
        fmt::Display::fmt(&self.value(), f)
    }
}
