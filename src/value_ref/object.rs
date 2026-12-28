//! A reference to an object. `lookup` finds its members by key.

mod lookup;

use crate::{
    document::NodeRef,
    value::Object,
    value_ref::{ObjectRefDuplicates, ObjectRefIter, ObjectRefKeys, ObjectRefMembers, ObjectRefValues, Target, ValueRef},
};

/// A reference to a JSON object, either in a [`Document`](crate::Document) or to an [`Object`].
///
/// It keeps the members in order and can hold a key more than once, so the name of each lookup says what it does then.
/// [`Object`] has a table of them. In an object with many members, a lookup doesn't read all of them. The iterators
/// only go forward, because a document has to walk from the first member to find another one.
///
/// `Display`, `==` and `Hash` work as for [`ValueRef`], which it converts into with `From`. You can also compare it
/// with an [`Object`].
///
/// ```
/// use jstrict::{Document, ObjectRef};
///
/// let doc = Document::parse(r#"{"name": "Ada", "born": 1815}"#)?;
/// let person = ObjectRef::try_from(doc.root())?;
/// assert!(person.contains_key("born"));
///
/// let mut lines = String::new();
/// for (key, value) in person {
///     lines += &format!("{key} = {value}\n");
/// }
/// assert_eq!(lines, "name = \"Ada\"\nborn = 1815\n");
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Clone, Copy)]
pub struct ObjectRef<'a> {
    /// What it refers to.
    target: ObjectTarget<'a>,
}

/// What an [`ObjectRef`] refers to.
#[derive(Clone, Copy)]
enum ObjectTarget<'a> {
    /// The object of a value.
    Object(&'a Object),
    /// An object in a document.
    Node(NodeRef<'a>),
}

impl<'a> ObjectRef<'a> {
    /// The object `node`.
    pub(super) const fn of_node(node: NodeRef<'a>) -> ObjectRef<'a> {
        ObjectRef {
            target: ObjectTarget::Node(node),
        }
    }

    /// Returns the number of members, counting every duplicate.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"a": 1, "a": 2}"#)?;
    /// assert_eq!(doc.root().as_object().map(|object| object.len()), Some(2));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn len(self) -> usize {
        match self.target {
            ObjectTarget::Object(object) => object.len(),
            ObjectTarget::Node(node) => node.len(),
        }
    }

    /// Whether the object has no members.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("{}")?;
    /// assert_eq!(
    ///     doc.root().as_object().map(|object| object.is_empty()),
    ///     Some(true)
    /// );
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        match self.target {
            ObjectTarget::Object(object) => object.is_empty(),
            ObjectTarget::Node(node) => node.is_empty(),
        }
    }

    /// Iterates over the members whose key already occurred earlier in the object, in order.
    ///
    /// To check that all keys are unique, see if `duplicates().next()` is `None`. This looks at this object only and
    /// not at the ones inside it. To check a whole text, parse it with
    /// [`ParseOptions::reject_duplicate_keys`](crate::ParseOptions::reject_duplicate_keys).
    ///
    /// ```
    /// use jstrict::{Document, ObjectRef};
    ///
    /// let doc = Document::parse("{\n  \"id\": 7,\n  \"id\": 8\n}")?;
    /// for member in ObjectRef::try_from(doc.root())?.duplicates() {
    ///     assert_eq!(member.key(), "id");
    ///     assert_eq!(member.key_location().map(|at| at.line()), Some(3));
    /// }
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn duplicates(self) -> ObjectRefDuplicates<'a> {
        ObjectRefDuplicates::of(self)
    }

    /// Iterates over the members as key and value pairs, in order.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"y": 2, "x": 1}"#)?;
    /// if let Some(point) = doc.root().as_object() {
    ///     let lines: Vec<String> = point
    ///         .iter()
    ///         .map(|(key, value)| format!("{key}={value}"))
    ///         .collect();
    ///     assert_eq!(lines, ["y=2", "x=1"]);
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn iter(self) -> ObjectRefIter<'a> {
        ObjectRefIter::of(self.members())
    }

    /// Iterates over the keys, in order. A duplicate key comes up every time it occurs.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"y": 2, "x": 1}"#)?;
    /// if let Some(point) = doc.root().as_object() {
    ///     assert_eq!(point.keys().collect::<Vec<_>>(), ["y", "x"]);
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn keys(self) -> ObjectRefKeys<'a> {
        ObjectRefKeys::of(self.members())
    }

    /// Iterates over the values, in order.
    ///
    /// ```
    /// use jstrict::{Document, ObjectRef};
    ///
    /// let doc = Document::parse(r#"{"shop": 12, "web": 30}"#)?;
    /// let orders = ObjectRef::try_from(doc.root())?.values();
    /// let total: u64 = orders.filter_map(|count| count.as_number()?.to_u64()).sum();
    /// assert_eq!(total, 42);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn values(self) -> ObjectRefValues<'a> {
        ObjectRefValues::of(self.members())
    }

    /// Iterates over the members with their locations in the source, in order.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("{\n  \"port\": 80\n}")?;
    /// if let Some(config) = doc.root().as_object() {
    ///     for member in config.members() {
    ///         assert_eq!(member.key(), "port");
    ///         assert_eq!(member.key_location().map(|at| at.line()), Some(2));
    ///     }
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn members(self) -> ObjectRefMembers<'a> {
        match self.target {
            ObjectTarget::Object(object) => ObjectRefMembers::of_object(object),
            ObjectTarget::Node(node) => ObjectRefMembers::of_node(node),
        }
    }
}

impl Object {
    /// Iterates over the members whose key already occurred earlier in the object, in order.
    ///
    /// To check that all keys are unique, see if `duplicates().next()` is `None`.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut person = Object::new();
    /// person.push("name", "Ada");
    /// person.push("name", "Grace");
    /// let again: Vec<&str> = person.duplicates().map(|member| member.key()).collect();
    /// assert_eq!(again, ["name"]);
    /// ```
    #[must_use]
    pub fn duplicates(&self) -> ObjectRefDuplicates<'_> {
        ObjectRef::from(self).duplicates()
    }
}

impl<'a> From<&'a Object> for ObjectRef<'a> {
    fn from(object: &'a Object) -> ObjectRef<'a> {
        ObjectRef {
            target: ObjectTarget::Object(object),
        }
    }
}

impl<'a> From<ObjectRef<'a>> for ValueRef<'a> {
    fn from(object: ObjectRef<'a>) -> ValueRef<'a> {
        ValueRef::new(match object.target {
            ObjectTarget::Object(object) => Target::Object(object),
            ObjectTarget::Node(node) => Target::Node(node),
        })
    }
}

impl<'a> IntoIterator for ObjectRef<'a> {
    type Item = (&'a str, ValueRef<'a>);
    type IntoIter = ObjectRefIter<'a>;

    #[inline]
    fn into_iter(self) -> ObjectRefIter<'a> {
        self.iter()
    }
}

/// Lets you write `for (key, value) in &object` for an [`Object`] and a reference alike.
impl<'a> IntoIterator for &ObjectRef<'a> {
    type Item = (&'a str, ValueRef<'a>);
    type IntoIter = ObjectRefIter<'a>;

    #[inline]
    fn into_iter(self) -> ObjectRefIter<'a> {
        self.iter()
    }
}
