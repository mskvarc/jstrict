//! Where a value is in the source of its document.

use crate::{
    location::Location,
    raw_value::RawValue,
    span::Span,
    value_ref::{Target, ValueRef},
};

impl<'a> ValueRef<'a> {
    /// Returns the text of the value exactly as it is in its [`Document`](crate::Document), or `None` if it's part of a
    /// [`Value`](crate::Value).
    ///
    /// Whitespace, escapes and the spelling of numbers are those of the source. To write any value as compact JSON, use
    /// `to_string`.
    ///
    /// Use this for a message or a comparison. If you want to store the JSON or write it again, [`raw`](ValueRef::raw)
    /// returns the same text as a type that doesn't need another check.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"size": [1.50, 2 ]}"#)?;
    /// assert_eq!(
    ///     doc.root().get_required("size")?.source(),
    ///     Some("[1.50, 2 ]")
    /// );
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn source(self) -> Option<&'a str> {
        match self.target() {
            Target::Value(_) | Target::Array(_) | Target::Object(_) => None,
            Target::Node(node) => node.document().source().get(node.span().range()),
        }
    }

    /// Returns the text of the value as JSON that's already checked, or `None` if it's part of a
    /// [`Value`](crate::Value).
    ///
    /// It's the same text as from [`source`](ValueRef::source), and the type proves that it was checked. You can keep
    /// it in your own type, and with the `serde` feature it's written exactly as it is. If it has to outlive the
    /// document, use `raw.to_owned()`. `Box::<RawValue>::from(value)` also works for a part of a
    /// [`Value`](crate::Value).
    ///
    /// ```
    /// use jstrict::{Document, RawValue};
    ///
    /// let doc = Document::parse(r#"{"tags": ["a" , "b"]}"#)?;
    /// let tags: Option<&RawValue> = doc.root().get_required("tags")?.raw();
    /// assert_eq!(tags.map(RawValue::as_str), Some(r#"["a" , "b"]"#));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn raw(self) -> Option<&'a RawValue> {
        self.source().map(RawValue::from_text)
    }

    /// Returns the bytes of the value in the source of its [`Document`](crate::Document), or `None` if it's part of a
    /// [`Value`](crate::Value).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("  [1, 2]  ")?;
    /// assert_eq!(doc.root().span().map(|span| span.range()), Some(2..8));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn span(self) -> Option<Span> {
        match self.target() {
            Target::Value(_) | Target::Array(_) | Target::Object(_) => None,
            Target::Node(node) => Some(node.span()),
        }
    }

    /// Returns the line and column of the value in the source of its [`Document`](crate::Document), or `None` if it's
    /// part of a [`Value`](crate::Value).
    ///
    /// This has to count lines and characters, which [`span`](ValueRef::span) doesn't. The first call reads the source
    /// up to the value. Later calls only read a small part of it, so it's fine to ask for the locations of many values
    /// one by one.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("{\n  \"port\": 80\n}")?;
    /// let port = doc.root().get_required("port")?;
    /// assert_eq!(
    ///     port.location().map(|at| at.to_string()).as_deref(),
    ///     Some("line 2, column 11")
    /// );
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn location(self) -> Option<Location> {
        match self.target() {
            Target::Value(_) | Target::Array(_) | Target::Object(_) => None,
            Target::Node(node) => Some(node.location()),
        }
    }
}
