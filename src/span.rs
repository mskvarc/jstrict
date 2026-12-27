//! A range of bytes in a source.

use core::ops::Range;

/// Where something is in the source of a [`Document`](crate::Document), as byte offsets.
///
/// If you only want the text of a value, use [`ValueRef::source`](crate::ValueRef::source).
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{"size": 1.50}"#)?;
/// let size = doc.root().get_required("size")?.span();
/// assert_eq!(size.map(|span| span.range()), Some(9..13));
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    /// The offset of the first byte.
    start: usize,
    /// The offset after the last byte, which is never less than `start`.
    end: usize,
}

impl Span {
    /// The bytes from `start` up to but not including `end`.
    pub(crate) const fn new(start: usize, end: usize) -> Span {
        Span { start, end }
    }

    /// Returns the offset of the first byte.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(" null ")?;
    /// assert_eq!(doc.root().span().map(|span| span.start()), Some(1));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub const fn start(self) -> usize {
        self.start
    }

    /// Returns the offset after the last byte.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(" null ")?;
    /// assert_eq!(doc.root().span().map(|span| span.end()), Some(5));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub const fn end(self) -> usize {
        self.end
    }

    /// Returns the offsets as a range, which you can slice the source with.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(" null ")?;
    /// if let Some(span) = doc.root().span() {
    ///     assert_eq!(doc.source().get(span.range()), Some("null"));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub const fn range(self) -> Range<usize> {
        self.start..self.end
    }
}
