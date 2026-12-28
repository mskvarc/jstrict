//! A reference to an array.

use crate::{
    document::NodeRef,
    value::Array,
    value_ref::{ArrayRefIter, Target, ValueRef},
};

/// A reference to a JSON array, either in a [`Document`](crate::Document) or to an [`Array`].
///
/// You can't index it with `[]`, because a document has to walk from the first item to find another one.
/// [`get`](ArrayRef::get) does that walk. For the same reason, the iterator only goes forward.
///
/// `Display`, `==` and `Hash` work as for [`ValueRef`], which it converts into with `From`. You can also compare it
/// with an [`Array`].
///
/// ```
/// use jstrict::{ArrayRef, Document, ShapeError};
///
/// let doc = Document::parse("[1, 2, 3]")?;
/// let ids = ArrayRef::try_from(doc.root())?;
/// let ids = ids
///     .iter()
///     .map(u32::try_from)
///     .collect::<Result<Vec<_>, ShapeError>>()?;
/// assert_eq!(ids, [1, 2, 3]);
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Clone, Copy)]
pub struct ArrayRef<'a> {
    /// What it refers to.
    target: ArrayTarget<'a>,
}

/// What an [`ArrayRef`] refers to.
#[derive(Clone, Copy)]
enum ArrayTarget<'a> {
    /// The array of a value.
    Array(&'a Array),
    /// An array in a document.
    Node(NodeRef<'a>),
}

impl<'a> ArrayRef<'a> {
    /// The array `node`.
    pub(super) const fn of_node(node: NodeRef<'a>) -> ArrayRef<'a> {
        ArrayRef {
            target: ArrayTarget::Node(node),
        }
    }

    /// Returns the number of items.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[1, 2]")?;
    /// assert_eq!(doc.root().as_array().map(|items| items.len()), Some(2));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn len(self) -> usize {
        match self.target {
            ArrayTarget::Array(array) => array.len(),
            ArrayTarget::Node(node) => node.len(),
        }
    }

    /// Whether the array has no items.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[]")?;
    /// assert_eq!(
    ///     doc.root().as_array().map(|items| items.is_empty()),
    ///     Some(true)
    /// );
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        match self.target {
            ArrayTarget::Array(array) => array.is_empty(),
            ArrayTarget::Node(node) => node.is_empty(),
        }
    }

    /// Returns the item at `index`, counted from 0, or `None` if there are too few.
    ///
    /// In an array of a document, this takes a step for each item before it. To read all of them, use
    /// [`iter`](ArrayRef::iter) and not a loop over the indexes, which would take the square of that.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"position": [16.4, 48.2]}"#)?;
    /// let position = doc.get_required("position")?.as_array();
    /// let latitude = position.and_then(|position| position.get(1));
    /// assert_eq!(latitude.and_then(|value| value.source()), Some("48.2"));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[doc(alias = "nth")]
    #[must_use]
    pub fn get(self, index: usize) -> Option<ValueRef<'a>> {
        self.iter().nth(index)
    }

    /// Returns the first item, or `None` if there isn't one.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"["https://example.org", {"term": "id"}]"#)?;
    /// let first = doc.root().as_array().and_then(|contexts| contexts.first());
    /// assert_eq!(
    ///     first.and_then(|first| first.as_str()),
    ///     Some("https://example.org")
    /// );
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn first(self) -> Option<ValueRef<'a>> {
        self.iter().next()
    }

    /// Returns the last item, or `None` if there isn't one.
    ///
    /// In an array of a document, this takes a step for each item, as [`get`](ArrayRef::get) does.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[[0, 0], [1, 0], [0, 0]]")?;
    /// let is_closed = doc
    ///     .root()
    ///     .as_array()
    ///     .is_some_and(|ring| ring.first() == ring.last());
    /// assert!(is_closed);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn last(self) -> Option<ValueRef<'a>> {
        self.get(self.len().checked_sub(1)?)
    }

    /// Iterates over the items, in order.
    ///
    /// ```
    /// use jstrict::{Document, ValueRef};
    ///
    /// let doc = Document::parse(r#"["a", 1, "b"]"#)?;
    /// if let Some(items) = doc.root().as_array() {
    ///     let strings: Vec<&str> = items.iter().filter_map(ValueRef::as_str).collect();
    ///     assert_eq!(strings, ["a", "b"]);
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn iter(self) -> ArrayRefIter<'a> {
        match self.target {
            ArrayTarget::Array(array) => ArrayRefIter::of_array(array),
            ArrayTarget::Node(node) => ArrayRefIter::of_node(node),
        }
    }
}

impl<'a> From<&'a Array> for ArrayRef<'a> {
    fn from(array: &'a Array) -> ArrayRef<'a> {
        ArrayRef {
            target: ArrayTarget::Array(array),
        }
    }
}

impl<'a> From<ArrayRef<'a>> for ValueRef<'a> {
    fn from(array: ArrayRef<'a>) -> ValueRef<'a> {
        ValueRef::new(match array.target {
            ArrayTarget::Array(array) => Target::Array(array),
            ArrayTarget::Node(node) => Target::Node(node),
        })
    }
}

impl<'a> IntoIterator for ArrayRef<'a> {
    type Item = ValueRef<'a>;
    type IntoIter = ArrayRefIter<'a>;

    #[inline]
    fn into_iter(self) -> ArrayRefIter<'a> {
        self.iter()
    }
}

/// Lets you write `for item in &array` for an [`Array`] and a reference alike.
impl<'a> IntoIterator for &ArrayRef<'a> {
    type Item = ValueRef<'a>;
    type IntoIter = ArrayRefIter<'a>;

    #[inline]
    fn into_iter(self) -> ArrayRefIter<'a> {
        self.iter()
    }
}
