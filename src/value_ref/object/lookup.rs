//! Lookups by key.

use crate::{
    document::{Found, NodeRef},
    shape_error::ShapeError,
    value::Matches,
    value_ref::{ObjectRef, ObjectRefGetAll, Target, ValueRef, object::ObjectTarget},
};

/// The value of a member of `object` that a lookup found.
fn value_at(object: NodeRef<'_>, found: Found) -> ValueRef<'_> {
    ValueRef::new(Target::Node(NodeRef::new(object.document(), found.key).value_of_key()))
}

impl<'a> ObjectRef<'a> {
    /// Whether at least one member has the key.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"a": null}"#)?;
    /// assert_eq!(
    ///     doc.root()
    ///         .as_object()
    ///         .map(|object| object.contains_key("a")),
    ///     Some(true)
    /// );
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn contains_key(self, key: &str) -> bool {
        self.first_position(key).is_some()
    }

    /// Returns the value of the only member with the key. It's an error if there isn't one.
    ///
    /// You get the JSON itself, so you can ask for its location or kind. To read it into a Rust type, use
    /// [`read_required`](ObjectRef::read_required).
    ///
    /// ```
    /// use jstrict::{Document, ObjectRef};
    ///
    /// let doc = Document::parse("\n{}")?;
    /// if let Err(error) = ObjectRef::try_from(doc.root())?.get_required("id") {
    ///     assert_eq!(
    ///         error.to_string(),
    ///         r#"missing key "id" in the object at line 2, column 1"#
    ///     );
    /// }
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`MissingKey`](crate::ShapeErrorKind::MissingKey) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    pub fn get_required(self, key: &str) -> Result<ValueRef<'a>, ShapeError> {
        self.get_optional(key)?
            .ok_or_else(|| ShapeError::missing_key(key, ValueRef::from(self).location()))
    }

    /// Returns the value of the only member with the key, or `None` if there isn't one.
    ///
    /// A member with the value `null` exists, so you get `Some` for it. [`read_optional`](ObjectRef::read_optional)
    /// treats `null` like a missing member, and reads into a Rust type.
    ///
    /// ```
    /// use jstrict::{Document, ObjectRef};
    ///
    /// let doc = Document::parse(r#"{"id": 7, "tag": "a", "tag": "b"}"#)?;
    /// let order = ObjectRef::try_from(doc.root())?;
    /// let id = order.get_optional("id")?;
    /// assert_eq!(id.and_then(|id| id.source()), Some("7"));
    /// assert_eq!(order.get_optional("note")?, None);
    /// assert!(order.get_optional("tag").is_err());
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey) if several members have the key.
    #[doc(alias = "get")]
    pub fn get_optional(self, key: &str) -> Result<Option<ValueRef<'a>>, ShapeError> {
        match self.matches(key) {
            Matches::None => Ok(None),
            Matches::One(value) => Ok(Some(value)),
            Matches::Several => Err(self.duplicate_key(key)),
        }
    }

    /// Returns the value of the last member with the key, or `None` if there isn't one.
    ///
    /// It skips the others silently, as `JSON.parse` of ECMAScript does. If you want an error for a duplicate key, use
    /// [`get_optional`](ObjectRef::get_optional).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"tag": "a", "tag": "b"}"#)?;
    /// let tag = doc
    ///     .root()
    ///     .as_object()
    ///     .and_then(|object| object.get_last("tag")?.as_str());
    /// assert_eq!(tag, Some("b"));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn get_last(self, key: &str) -> Option<ValueRef<'a>> {
        match self.target {
            ObjectTarget::Object(object) => object.get_last(key).map(ValueRef::from),
            ObjectTarget::Node(node) => {
                let (_, last) = node.find(key)?;
                Some(value_at(node, last))
            }
        }
    }

    /// Iterates over the values of all members with the key, in order.
    ///
    /// ```
    /// use jstrict::{Document, ObjectRef, ValueRef};
    ///
    /// let doc = Document::parse(r#"{"tag": "a", "id": 7, "tag": "b"}"#)?;
    /// let tags = ObjectRef::try_from(doc.root())?.get_all("tag");
    /// assert_eq!(
    ///     tags.filter_map(ValueRef::as_str).collect::<Vec<_>>(),
    ///     ["a", "b"]
    /// );
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn get_all(self, key: &str) -> ObjectRefGetAll<'a> {
        match self.target {
            ObjectTarget::Object(object) => ObjectRefGetAll::of_object(object, key),
            ObjectTarget::Node(node) => ObjectRefGetAll::of_node(node, key),
        }
    }

    /// The error that several members have the key, with the locations of the first two if they have any.
    #[cold]
    pub(in crate::value_ref) fn duplicate_key(self, key: &str) -> ShapeError {
        let (first, second) = match self.target {
            ObjectTarget::Object(_) => (None, None),
            ObjectTarget::Node(node) => {
                let location = |found: Found| NodeRef::new(node.document(), found.key).location();
                let first = node.first(key);
                (first.map(location), first.and_then(|first| node.following(first)).map(location))
            }
        };
        ShapeError::duplicate_key(key, first, second)
    }

    /// The members with the key.
    pub(crate) fn matches(self, key: &str) -> Matches<ValueRef<'a>> {
        match self.target {
            ObjectTarget::Object(object) => match object.matches(key) {
                Matches::None => Matches::None,
                Matches::One(value) => Matches::One(ValueRef::from(value)),
                Matches::Several => Matches::Several,
            },
            ObjectTarget::Node(node) => match node.find(key) {
                None => Matches::None,
                Some((first, last)) if first == last => Matches::One(value_at(node, first)),
                Some(_) => Matches::Several,
            },
        }
    }

    /// The index of the first member with the key, counted from 0.
    pub(in crate::value_ref) fn first_position(self, key: &str) -> Option<usize> {
        match self.target {
            ObjectTarget::Object(object) => object.first_position(key),
            ObjectTarget::Node(node) => node.first(key).map(|first| first.position),
        }
    }
}
