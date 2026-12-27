//! Lookups by key through a reference to what has to be an object.

use crate::{
    document::Document,
    shape_error::ShapeError,
    value_ref::{ObjectRef, ObjectRefGetAll, ValueRef},
};

impl<'a> ValueRef<'a> {
    /// Returns the value of the only member with the key. The value you call it on has to be an object with that
    /// member.
    ///
    /// You get the JSON itself, so you can ask for its location or kind, or step into the next object. To read it into
    /// a Rust type, use [`read_required`](ValueRef::read_required).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"server": {"port": 8080}}"#)?;
    /// let port = doc.root().get_required("server")?.get_required("port")?;
    /// assert_eq!(u16::try_from(port)?, 8080);
    /// assert_eq!(port.location().map(|at| at.column()), Some(21));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind), [`MissingKey`](crate::ShapeErrorKind::MissingKey) or
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    pub fn get_required(self, key: &str) -> Result<ValueRef<'a>, ShapeError> {
        ObjectRef::try_from(self)?.get_required(key)
    }

    /// Returns the value of the only member with the key, or `None` if there isn't one. The value you call it on has to
    /// be an object.
    ///
    /// A member with the value `null` exists, so you get `Some` for it. [`read_optional`](ValueRef::read_optional)
    /// treats `null` like a missing member, and reads into a Rust type.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let changes = Document::parse(r#"{"note": null}"#)?;
    /// let note = match changes.root().get_optional("note")? {
    ///     None => "stays",
    ///     Some(note) if note.is_null() => "goes",
    ///     Some(_) => "changes",
    /// };
    /// assert_eq!(note, "goes");
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    #[doc(alias = "get")]
    pub fn get_optional(self, key: &str) -> Result<Option<ValueRef<'a>>, ShapeError> {
        ObjectRef::try_from(self)?.get_optional(key)
    }

    /// Returns the value of the last member with the key, or `None` if there isn't one. The value you call it on has to
    /// be an object.
    ///
    /// It skips the others silently, as `JSON.parse` of ECMAScript does. If you want an error for a duplicate key, use
    /// [`get_optional`](ValueRef::get_optional).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"tag": "a", "tag": "b"}"#)?;
    /// let tag = doc.root().get_last("tag")?;
    /// assert_eq!(tag.and_then(|tag| tag.as_str()), Some("b"));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind).
    pub fn get_last(self, key: &str) -> Result<Option<ValueRef<'a>>, ShapeError> {
        Ok(ObjectRef::try_from(self)?.get_last(key))
    }

    /// Iterates over the values of all members with the key, in order. The value you call it on has to be an object.
    ///
    /// ```
    /// use jstrict::{Document, ValueRef};
    ///
    /// let doc = Document::parse(r#"{"tag": "a", "id": 7, "tag": "b"}"#)?;
    /// let tags = doc.root().get_all("tag")?.filter_map(ValueRef::as_str);
    /// assert_eq!(tags.collect::<Vec<_>>(), ["a", "b"]);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind).
    pub fn get_all(self, key: &str) -> Result<ObjectRefGetAll<'a>, ShapeError> {
        Ok(ObjectRef::try_from(self)?.get_all(key))
    }
}

impl Document {
    /// Returns the value of the only member with the key. The root of the document has to be an object with that
    /// member.
    ///
    /// It's [`ValueRef::get_required`] on the [`root`](Document::root), and usually your first step into nested
    /// objects.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"server": {"port": 8080}}"#)?;
    /// let port: u16 = doc.get_required("server")?.read_required("port")?;
    /// assert_eq!(port, 8080);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::get_required`].
    pub fn get_required(&self, key: &str) -> Result<ValueRef<'_>, ShapeError> {
        self.root().get_required(key)
    }

    /// Returns the value of the only member with the key, or `None` if there isn't one. The root of the document has to
    /// be an object.
    ///
    /// It's [`ValueRef::get_optional`] on the [`root`](Document::root).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let changes = Document::parse(r#"{"note": null}"#)?;
    /// assert!(
    ///     changes
    ///         .get_optional("note")?
    ///         .is_some_and(|note| note.is_null())
    /// );
    /// assert!(changes.get_optional("total")?.is_none());
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::get_optional`].
    #[doc(alias = "get")]
    pub fn get_optional(&self, key: &str) -> Result<Option<ValueRef<'_>>, ShapeError> {
        self.root().get_optional(key)
    }
}
