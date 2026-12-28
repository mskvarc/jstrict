//! The iterators over the items of an array and the members of an object. `halves` has the ones that return only keys
//! or only values.

mod halves;

pub use crate::value_ref::iter::halves::{ObjectRefKeys, ObjectRefValues};

use crate::{
    document::{Children, Document, Found, NodeRef},
    value::{Array, Object, ObjectGetAll, ObjectIter, Value},
    value_ref::{Member, ObjectRef, Target, ValueRef},
};
use core::{
    fmt,
    iter::{Enumerate, FusedIterator},
    slice,
};

/// The remaining items or members of a container in a document.
#[derive(Clone, Copy)]
struct Nodes<'a> {
    /// The document.
    document: &'a Document,
    /// The remaining nodes.
    children: Children,
    /// How many items or members remain.
    left: usize,
}

impl<'a> Nodes<'a> {
    /// All of `container`.
    #[inline]
    fn of(container: NodeRef<'a>) -> Nodes<'a> {
        let (children, left) = container.children_and_len();
        Nodes {
            document: container.document(),
            children,
            left,
        }
    }

    /// The next item of an array.
    #[inline]
    fn item(&mut self) -> Option<ValueRef<'a>> {
        let (item, _) = self.children.next_child(self.document.table())?;
        self.left -= 1;
        Some(ValueRef::new(Target::Node(NodeRef::new(self.document, item))))
    }

    /// The next member of an object.
    #[inline]
    fn member(&mut self) -> Option<Member<'a>> {
        let key = self.children.next_key(self.document.table())?;
        self.left -= 1;
        Some(Member::of_node(NodeRef::new(self.document, key)))
    }
}

/// Where the parts of a container come from: an iterator over a value, or the nodes of a document.
#[derive(Clone)]
enum Parts<'a, I> {
    /// From a value.
    Value(I),
    /// From a document.
    Nodes(Nodes<'a>),
}

impl<I: ExactSizeIterator> Parts<'_, I> {
    /// How many remain.
    #[inline]
    fn left(&self) -> usize {
        match self {
            Parts::Value(parts) => parts.len(),
            Parts::Nodes(nodes) => nodes.left,
        }
    }
}

/// The iterator of [`ArrayRef::iter`](crate::ArrayRef::iter): the items, in order.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse("[true, false]")?;
/// if let Some(flags) = doc.root().as_array() {
///     assert!(flags.iter().any(|flag| flag.as_bool() == Some(true)));
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct ArrayRefIter<'a> {
    /// The remaining items.
    parts: Parts<'a, slice::Iter<'a, Value>>,
}

impl<'a> ArrayRefIter<'a> {
    /// The items of `array`.
    #[inline]
    pub(super) fn of_array(array: &'a Array) -> ArrayRefIter<'a> {
        ArrayRefIter {
            parts: Parts::Value(array.iter()),
        }
    }

    /// The items of the array `node`.
    #[inline]
    pub(super) fn of_node(node: NodeRef<'a>) -> ArrayRefIter<'a> {
        ArrayRefIter {
            parts: Parts::Nodes(Nodes::of(node)),
        }
    }
}

impl<'a> Iterator for ArrayRefIter<'a> {
    type Item = ValueRef<'a>;

    #[inline]
    fn next(&mut self) -> Option<ValueRef<'a>> {
        match &mut self.parts {
            Parts::Value(items) => items.next().map(ValueRef::from),
            Parts::Nodes(nodes) => nodes.item(),
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.parts.left(), Some(self.parts.left()))
    }

    fn count(self) -> usize {
        self.parts.left()
    }

    fn nth(&mut self, position: usize) -> Option<ValueRef<'a>> {
        match &mut self.parts {
            Parts::Value(items) => items.nth(position).map(ValueRef::from),
            Parts::Nodes(nodes) => {
                (0..position).try_for_each(|_| nodes.item().map(|_| ()))?;
                nodes.item()
            }
        }
    }
}

impl ExactSizeIterator for ArrayRefIter<'_> {}

/// The iterator of [`ObjectRef::iter`](crate::ObjectRef::iter): the members as key and value pairs, in order.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{"a": 1, "b": 2}"#)?;
/// if let Some(object) = doc.root().as_object() {
///     assert_eq!(object.iter().map(|(key, _)| key).collect::<String>(), "ab");
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct ObjectRefIter<'a> {
    /// The remaining members.
    members: ObjectRefMembers<'a>,
}

impl<'a> ObjectRefIter<'a> {
    /// The pairs of `members`.
    pub(super) const fn of(members: ObjectRefMembers<'a>) -> ObjectRefIter<'a> {
        ObjectRefIter { members }
    }
}

impl<'a> Iterator for ObjectRefIter<'a> {
    type Item = (&'a str, ValueRef<'a>);

    #[inline]
    fn next(&mut self) -> Option<(&'a str, ValueRef<'a>)> {
        self.members.next().map(|member| (member.key(), member.value()))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.members.size_hint()
    }
}

impl ExactSizeIterator for ObjectRefIter<'_> {}

/// The iterator of [`ObjectRef::members`](crate::ObjectRef::members): the members with their locations, in order.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{"a": 1, "b": 2}"#)?;
/// if let Some(object) = doc.root().as_object() {
///     let spans = object.members().filter_map(|member| member.key_span());
///     assert_eq!(spans.map(|span| span.start()).collect::<Vec<_>>(), [1, 9]);
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct ObjectRefMembers<'a> {
    /// The remaining members.
    parts: Parts<'a, ObjectIter<'a>>,
}

impl<'a> ObjectRefMembers<'a> {
    /// The members of `object`.
    #[inline]
    pub(super) fn of_object(object: &'a Object) -> ObjectRefMembers<'a> {
        ObjectRefMembers {
            parts: Parts::Value(object.iter()),
        }
    }

    /// The members of the object `node`.
    #[inline]
    pub(super) fn of_node(node: NodeRef<'a>) -> ObjectRefMembers<'a> {
        ObjectRefMembers {
            parts: Parts::Nodes(Nodes::of(node)),
        }
    }
}

impl<'a> Iterator for ObjectRefMembers<'a> {
    type Item = Member<'a>;

    #[inline]
    fn next(&mut self) -> Option<Member<'a>> {
        match &mut self.parts {
            Parts::Value(members) => members.next().map(Member::of_pair),
            Parts::Nodes(nodes) => nodes.member(),
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.parts.left(), Some(self.parts.left()))
    }
}

impl ExactSizeIterator for ObjectRefMembers<'_> {}

/// The iterator of [`ObjectRef::get_all`](crate::ObjectRef::get_all): the values of all members with one key, in order.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{"tag": "a", "tag": "b"}"#)?;
/// if let Some(object) = doc.root().as_object() {
///     assert_eq!(object.get_all("tag").count(), 2);
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct ObjectRefGetAll<'a> {
    /// The remaining members.
    rest: Rest<'a>,
}

/// The remaining members with one key.
#[derive(Clone)]
enum Rest<'a> {
    /// From the object of a value.
    Value(ObjectGetAll<'a>),
    /// From an object in a document, starting with the next one.
    Nodes(NodeRef<'a>, Option<Found>),
}

impl<'a> ObjectRefGetAll<'a> {
    /// The values in `object` with the key `key`.
    #[inline]
    pub(super) fn of_object(object: &'a Object, key: &str) -> ObjectRefGetAll<'a> {
        ObjectRefGetAll {
            rest: Rest::Value(object.get_all(key)),
        }
    }

    /// The values in the object `node` with the key `key`.
    #[inline]
    pub(super) fn of_node(node: NodeRef<'a>, key: &str) -> ObjectRefGetAll<'a> {
        ObjectRefGetAll {
            rest: Rest::Nodes(node, node.first(key)),
        }
    }
}

impl<'a> Iterator for ObjectRefGetAll<'a> {
    type Item = ValueRef<'a>;

    #[inline]
    fn next(&mut self) -> Option<ValueRef<'a>> {
        match &mut self.rest {
            Rest::Value(values) => values.next().map(ValueRef::from),
            Rest::Nodes(object, next) => {
                let found = next.take()?;
                *next = object.following(found);
                Some(Member::of_node(NodeRef::new(object.document(), found.key)).value())
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.rest {
            Rest::Value(values) => values.size_hint(),
            Rest::Nodes(_, None) => (0, Some(0)),
            Rest::Nodes(object, Some(next)) => (1, Some(object.len() - next.position)),
        }
    }
}

/// The iterator of [`ObjectRef::duplicates`](crate::ObjectRef::duplicates) and
/// [`Object::duplicates`](crate::Object::duplicates): the members whose key already occurred, in order.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{"tag": "a", "tag": "b", "tag": "c"}"#)?;
/// if let Some(object) = doc.root().as_object() {
///     assert_eq!(object.duplicates().count(), 2);
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct ObjectRefDuplicates<'a> {
    /// The object.
    object: ObjectRef<'a>,
    /// The remaining members, with their indices.
    members: Enumerate<ObjectRefMembers<'a>>,
}

impl<'a> ObjectRefDuplicates<'a> {
    /// The duplicates in `object`.
    pub(super) fn of(object: ObjectRef<'a>) -> ObjectRefDuplicates<'a> {
        ObjectRefDuplicates {
            object,
            members: object.members().enumerate(),
        }
    }
}

impl<'a> Iterator for ObjectRefDuplicates<'a> {
    type Item = Member<'a>;

    #[inline]
    fn next(&mut self) -> Option<Member<'a>> {
        let object = self.object;
        let is_first = |position: usize, member: &Member<'_>| object.first_position(member.key()) == Some(position);
        self.members.find(|(position, member)| !is_first(*position, member)).map(|(_, member)| member)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, self.members.size_hint().1)
    }
}

/// A `Debug` that lists the remaining elements, and the promise that an iterator that has ended stays that way.
macro_rules! lists_what_is_left {
    ($($name:ident)*) => {$(
        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.clone()).finish()
            }
        }

        impl FusedIterator for $name<'_> {}
    )*};
}

lists_what_is_left!(ArrayRefIter ObjectRefIter ObjectRefKeys ObjectRefValues ObjectRefMembers ObjectRefGetAll ObjectRefDuplicates);

#[cfg(test)]
mod tests {
    use crate::{
        value::{Array, Object},
        value_ref::{ArrayRef, Member, ObjectRef, ValueRef},
    };
    use alloc::vec::Vec;

    #[test]
    fn a_view_of_an_array_gives_its_items() {
        let array: Array = ["a", "b"].into_iter().collect();
        let mut items = ArrayRef::from(&array).iter();
        assert_eq!(items.len(), 2);
        assert_eq!(items.next().and_then(ValueRef::as_str), Some("a"));
        assert_eq!(items.size_hint(), (1, Some(1)));
        assert_eq!(items.next().and_then(ValueRef::as_str), Some("b"));
        assert!(items.next().is_none());
    }

    #[test]
    fn a_view_of_an_object_gives_its_members_matches_and_duplicates() {
        let object: Object = [("a", "1"), ("b", "2"), ("a", "3")].into_iter().collect();
        let duplicates: Vec<_> = object.duplicates().filter_map(|member| member.value().as_str()).collect();
        assert_eq!(duplicates, ["3"]);
        let object = ObjectRef::from(&object);
        assert_eq!(object.members().map(Member::key).collect::<Vec<_>>(), ["a", "b", "a"]);
        let pairs: Vec<_> = object.iter().filter_map(|(key, value)| Some((key, value.as_str()?))).collect();
        assert_eq!(pairs, [("a", "1"), ("b", "2"), ("a", "3")]);
        assert!(object.keys().eq(["a", "b", "a"]));
        assert!(object.values().map(ValueRef::as_str).eq([Some("1"), Some("2"), Some("3")]));
        assert_eq!((object.iter().len(), object.members().len()), (3, 3));
        assert_eq!((object.keys().len(), object.values().len()), (3, 3));
        assert_eq!(object.get_all("a").filter_map(ValueRef::as_str).collect::<Vec<_>>(), ["1", "3"]);
        assert_eq!(object.get_last("a").and_then(ValueRef::as_str), Some("3"));
    }
}
