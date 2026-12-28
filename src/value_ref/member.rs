//! A member of an object, with its locations.

use crate::{
    document::NodeRef,
    location::Location,
    span::Span,
    value::Value,
    value_ref::{Target, ValueRef},
};

/// A key and a value of an object, with their locations in the source of a [`Document`](crate::Document).
///
/// You get it from [`ObjectRef::members`](crate::ObjectRef::members). If you don't need locations, use
/// [`ObjectRef::iter`](crate::ObjectRef::iter), which returns pairs.
///
/// ```
/// use jstrict::{Document, ObjectRef};
///
/// let doc = Document::parse(r#"{"id": 7}"#)?;
/// for member in ObjectRef::try_from(doc.root())?.members() {
///     assert_eq!(member.key(), "id");
///     assert_eq!(member.value().to_string(), "7");
/// }
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Clone, Copy)]
pub struct Member<'a> {
    /// What it refers to.
    target: MemberTarget<'a>,
}

/// What a [`Member`] refers to.
#[derive(Clone, Copy)]
enum MemberTarget<'a> {
    /// The key and the value of an object.
    Pair(&'a str, &'a Value),
    /// The key of an object in a document.
    Node(NodeRef<'a>),
}

impl<'a> Member<'a> {
    /// The member of a value.
    pub(super) const fn of_pair((key, value): (&'a str, &'a Value)) -> Member<'a> {
        Member {
            target: MemberTarget::Pair(key, value),
        }
    }

    /// The member with the key `key`.
    pub(super) const fn of_node(key: NodeRef<'a>) -> Member<'a> {
        Member {
            target: MemberTarget::Node(key),
        }
    }

    /// Returns the key, without quotes and escapes.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"caf\u00e9": 1}"#)?;
    /// let member = doc
    ///     .root()
    ///     .as_object()
    ///     .and_then(|object| object.members().next());
    /// assert_eq!(member.map(|member| member.key()), Some("café"));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn key(self) -> &'a str {
        match self.target {
            MemberTarget::Pair(key, _) => key,
            MemberTarget::Node(key) => key.key_text(),
        }
    }

    /// Returns the value.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"a": true}"#)?;
    /// let member = doc
    ///     .root()
    ///     .as_object()
    ///     .and_then(|object| object.members().next());
    /// assert_eq!(
    ///     member.and_then(|member| member.value().as_bool()),
    ///     Some(true)
    /// );
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn value(self) -> ValueRef<'a> {
        match self.target {
            MemberTarget::Pair(_, value) => ValueRef::from(value),
            MemberTarget::Node(key) => ValueRef::new(Target::Node(key.value_of_key())),
        }
    }

    /// Returns the bytes from the opening quote of the key to the end of the value, or `None` if the member isn't part
    /// of a [`Document`](crate::Document) but of an [`Object`](crate::Object).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{ "a" : 1 }"#)?;
    /// let member = doc
    ///     .root()
    ///     .as_object()
    ///     .and_then(|object| object.members().next()?.span());
    /// assert_eq!(member.map(|span| span.range()), Some(2..9));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn span(self) -> Option<Span> {
        Some(Span::new(self.key_span()?.start(), self.value().span()?.end()))
    }

    /// Returns the bytes of the key including its quotes, or `None` if the member isn't part of a
    /// [`Document`](crate::Document) but of an [`Object`](crate::Object).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{ "a" : 1 }"#)?;
    /// let key = doc
    ///     .root()
    ///     .as_object()
    ///     .and_then(|object| object.members().next()?.key_span());
    /// assert_eq!(key.map(|span| span.range()), Some(2..5));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn key_span(self) -> Option<Span> {
        match self.target {
            MemberTarget::Pair(_, _) => None,
            MemberTarget::Node(key) => Some(key.span()),
        }
    }

    /// Returns the line and column of the key, or `None` if the member isn't part of a [`Document`](crate::Document)
    /// but of an [`Object`](crate::Object).
    ///
    /// This has to count lines, which [`key_span`](Member::key_span) doesn't. For the location of the value, use
    /// `value().location()`.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("{\n  \"port\": 80\n}")?;
    /// let key = doc
    ///     .root()
    ///     .as_object()
    ///     .and_then(|object| object.members().next()?.key_location());
    /// assert_eq!(key.map(|at| (at.line(), at.column())), Some((2, 3)));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn key_location(self) -> Option<Location> {
        match self.target {
            MemberTarget::Pair(_, _) => None,
            MemberTarget::Node(key) => Some(key.location()),
        }
    }
}
