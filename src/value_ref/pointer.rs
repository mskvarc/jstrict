//! JSON Pointer (RFC 6901) in a document or a value.

use crate::{
    document::Document,
    pointer,
    shape_error::ShapeError,
    value_ref::{ValueRef, View},
};

impl<'a> ValueRef<'a> {
    /// Returns the value that a JSON Pointer (RFC 6901) leads to.
    ///
    /// Each step of a pointer comes after a slash, and it's the key of a member or the index of an item, counted from
    /// 0. In a key, `~` is written as `~0` and a slash as `~1`. The empty pointer leads to the value you call it on.
    ///
    /// [`Location::path_in`](crate::Location::path_in) and the [`path`](crate::iter::ValueRefWalk::path) of a walk give
    /// you such pointers. An item of an array in a document takes a step for each item before it.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"paths": {"/users": ["get", "post"]}}"#)?;
    /// let method = doc.root().pointer("/paths/~1users/1")?;
    /// assert_eq!(method.as_str(), Some("post"));
    ///
    /// if let Err(error) = doc.root().pointer("/paths/~1users/2") {
    ///     assert_eq!(
    ///         error.to_string(),
    ///         r#"missing item "2" in the array at line 1, column 22"#
    ///     );
    /// }
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidPointer`](crate::ShapeErrorKind::InvalidPointer) if the text isn't a JSON Pointer. If a step leads
    /// nowhere, you get [`MissingKey`](crate::ShapeErrorKind::MissingKey) from an object,
    /// [`MissingItem`](crate::ShapeErrorKind::MissingItem) from an array and
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind) from any other value. It's
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey) if several members have the key, because RFC 6901 section 4
    /// leaves it undefined which of them a pointer means.
    pub fn pointer(self, pointer: &str) -> Result<ValueRef<'a>, ShapeError> {
        let mut steps = pointer::steps(pointer).ok_or_else(|| ShapeError::invalid_pointer(pointer))?;
        steps.try_fold(self, |value, step| match value.view() {
            View::Array(items) => {
                let item = pointer::index(&step).and_then(|index| items.get(index));
                item.ok_or_else(|| ShapeError::missing_item(&step, value.location()))
            }
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) | View::Object(_) => value.get_required(&step),
        })
    }
}

impl Document {
    /// Returns the value that a JSON Pointer (RFC 6901) leads to from the root.
    ///
    /// It's [`ValueRef::pointer`] on the [`root`](Document::root), and its docs explain how a pointer is written.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"server": {"ports": [80, 443]}}"#)?;
    /// assert_eq!(u16::try_from(doc.pointer("/server/ports/1")?)?, 443);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::pointer`].
    pub fn pointer(&self, pointer: &str) -> Result<ValueRef<'_>, ShapeError> {
        self.root().pointer(pointer)
    }
}
