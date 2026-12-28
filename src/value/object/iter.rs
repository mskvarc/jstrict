//! The iterators over the members of an object.

use crate::value::{
    Object,
    Str,
    Value,
    list::Parts,
    object::{
        member::{Count, Member},
        members::Members,
    },
};
use core::{fmt, iter::FusedIterator, panic::UnwindSafe, slice};

/// The key and the value of a member, borrowed.
fn pair(member: &Member) -> (&str, &Value) {
    (&member.key, &member.value)
}

/// The key of a member, borrowed.
fn key(member: &Member) -> &str {
    &member.key
}

/// The value of a member, borrowed.
fn value(member: &Member) -> &Value {
    &member.value
}

/// Iterates over the members of an object as they're stored, in order.
pub(crate) struct ObjectMembers<'a> {
    /// The remaining members.
    members: slice::Iter<'a, Member>,
}

impl<'a> ObjectMembers<'a> {
    /// Starts before the first of `members`.
    pub(super) fn new(members: &'a [Member]) -> ObjectMembers<'a> {
        ObjectMembers { members: members.iter() }
    }
}

impl<'a> Iterator for ObjectMembers<'a> {
    type Item = (&'a Str, &'a Value);

    #[inline]
    fn next(&mut self) -> Option<(&'a Str, &'a Value)> {
        self.members.next().map(|member| (&member.key, &member.value))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.members.size_hint()
    }
}

impl ExactSizeIterator for ObjectMembers<'_> {}

/// Defines a borrowing iterator over the members of an object. Each one returns something from a member, at either end.
macro_rules! member_iterator {
    ($(#[$doc:meta])* $name:ident gives $item:ty, by $part:path) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct $name<'a> {
            /// The remaining members.
            members: slice::Iter<'a, Member>,
        }

        impl<'a> $name<'a> {
            /// Starts before the first of `members`.
            pub(super) fn new(members: &'a [Member]) -> $name<'a> {
                $name { members: members.iter() }
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.clone()).finish()
            }
        }

        impl<'a> Iterator for $name<'a> {
            type Item = $item;

            fn next(&mut self) -> Option<$item> {
                self.members.next().map($part)
            }

            fn size_hint(&self) -> (usize, Option<usize>) {
                self.members.size_hint()
            }
        }

        impl<'a> DoubleEndedIterator for $name<'a> {
            fn next_back(&mut self) -> Option<$item> {
                self.members.next_back().map($part)
            }
        }

        impl ExactSizeIterator for $name<'_> {}

        impl FusedIterator for $name<'_> {}
    };
}

member_iterator! {
    /// The iterator of [`Object::iter`]: the members as key and value pairs, in order.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let point: Object = [("x", 1), ("y", 2)].into_iter().collect();
    /// assert_eq!(point.iter().next_back().map(|(key, _)| key), Some("y"));
    /// ```
    ObjectIter gives (&'a str, &'a Value), by pair
}

member_iterator! {
    /// The iterator of [`Object::keys`]: the keys, in order.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let point: Object = [("x", 1), ("y", 2)].into_iter().collect();
    /// assert_eq!(point.keys().position(|key| key == "y"), Some(1));
    /// ```
    ObjectKeys gives &'a str, by key
}

member_iterator! {
    /// The iterator of [`Object::values`]: the values, in order.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let flags: Object = [("a", true), ("b", false)].into_iter().collect();
    /// assert!(!flags.values().all(|flag| flag.as_bool() == Some(true)));
    /// ```
    ObjectValues gives &'a Value, by value
}

/// The iterator of [`Object::get_all`]: the values of all members with one key, in order.
///
/// ```
/// use jstrict::Object;
///
/// let headers: Object = [("cookie", "a=1"), ("cookie", "b=2")].into_iter().collect();
/// assert_eq!(headers.get_all("cookie").count(), 2);
/// ```
#[derive(Clone)]
pub struct ObjectGetAll<'a> {
    /// The members of the object.
    members: &'a Members,
    /// The index of the next match, or `None` if there are no more.
    next: Option<usize>,
}

impl<'a> ObjectGetAll<'a> {
    /// Starts at the first of `members` with the key `key`.
    pub(super) fn new(members: &'a Members, key: &str) -> ObjectGetAll<'a> {
        ObjectGetAll {
            members,
            next: members.first(key),
        }
    }
}

impl fmt::Debug for ObjectGetAll<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<'a> Iterator for ObjectGetAll<'a> {
    type Item = &'a Value;

    fn next(&mut self) -> Option<&'a Value> {
        let position = self.next?;
        self.next = self.members.following(position);
        self.members.as_slice().get(position).map(value)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self.next {
            None => (0, Some(0)),
            Some(next) => (1, Some(self.members.as_slice().len() - next)),
        }
    }
}

impl FusedIterator for ObjectGetAll<'_> {}

/// The iterator of [`Object::iter_mut`]: the members as key and value pairs, in order, with values you can change.
///
/// ```
/// use jstrict::{Object, json};
///
/// let mut flags: Object = [("a", true), ("b", false)].into_iter().collect();
/// for (_, flag) in &mut flags {
///     *flag = json!([flag.take()]);
/// }
/// assert_eq!(flags.to_string(), r#"{"a":[true],"b":[false]}"#);
/// ```
pub struct ObjectIterMut<'a> {
    /// The remaining members.
    members: slice::IterMut<'a, Member>,
}

impl<'a> ObjectIterMut<'a> {
    /// Starts before the first of `members`.
    pub(super) fn new(members: &'a mut [Member]) -> ObjectIterMut<'a> {
        ObjectIterMut { members: members.iter_mut() }
    }
}

impl fmt::Debug for ObjectIterMut<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.members.as_slice().iter().map(pair)).finish()
    }
}

impl<'a> Iterator for ObjectIterMut<'a> {
    type Item = (&'a str, &'a mut Value);

    fn next(&mut self) -> Option<(&'a str, &'a mut Value)> {
        self.members.next().map(|member| (&*member.key, &mut member.value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.members.size_hint()
    }
}

impl DoubleEndedIterator for ObjectIterMut<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members.next_back().map(|member| (&*member.key, &mut member.value))
    }
}

impl ExactSizeIterator for ObjectIterMut<'_> {}

impl FusedIterator for ObjectIterMut<'_> {}

/// If something panics between two steps, each member is as it was or as the caller set it, so the object is still
/// usable.
impl UnwindSafe for ObjectIterMut<'_> {}

/// The iterator of [`Object::values_mut`]: the values, in order, for you to change.
///
/// ```
/// use jstrict::{Object, Value};
///
/// let mut readings: Object = [("roof", 21), ("cellar", 14)].into_iter().collect();
/// if let Some(last) = readings.values_mut().next_back() {
///     *last = Value::Null;
/// }
/// assert_eq!(readings.to_string(), r#"{"roof":21,"cellar":null}"#);
/// ```
pub struct ObjectValuesMut<'a> {
    /// The remaining members.
    members: ObjectIterMut<'a>,
}

impl<'a> ObjectValuesMut<'a> {
    /// The values of `members`.
    pub(super) fn new(members: ObjectIterMut<'a>) -> ObjectValuesMut<'a> {
        ObjectValuesMut { members }
    }
}

impl fmt::Debug for ObjectValuesMut<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.members.members.as_slice().iter().map(value)).finish()
    }
}

impl<'a> Iterator for ObjectValuesMut<'a> {
    type Item = &'a mut Value;

    fn next(&mut self) -> Option<&'a mut Value> {
        self.members.next().map(|(_, value)| value)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.members.size_hint()
    }
}

impl<'a> DoubleEndedIterator for ObjectValuesMut<'a> {
    fn next_back(&mut self) -> Option<&'a mut Value> {
        self.members.next_back().map(|(_, value)| value)
    }
}

impl ExactSizeIterator for ObjectValuesMut<'_> {}

impl FusedIterator for ObjectValuesMut<'_> {}

/// An iterator that moves the members out of an [`Object`] as key and value pairs, in order.
///
/// ```
/// use jstrict::Object;
///
/// let point: Object = [("x", 1), ("y", 2)].into_iter().collect();
/// let mut moved = Object::new();
/// for (key, value) in point {
///     moved.insert(key.to_uppercase(), value);
/// }
/// assert_eq!(moved.to_string(), r#"{"X":1,"Y":2}"#);
/// ```
#[derive(Clone)]
pub struct ObjectIntoIter {
    /// The remaining members.
    members: Parts<Member, Count>,
}

impl fmt::Debug for ObjectIntoIter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.members.as_slice().iter().map(pair)).finish()
    }
}

/// The key and the value of a member that leaves its object.
fn taken(member: Member) -> (Str, Value) {
    (member.key.settle(), member.value.settle())
}

impl Iterator for ObjectIntoIter {
    type Item = (Str, Value);

    fn next(&mut self) -> Option<(Str, Value)> {
        self.members.next().map(taken)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.members.as_slice().len();
        (left, Some(left))
    }
}

impl DoubleEndedIterator for ObjectIntoIter {
    fn next_back(&mut self) -> Option<(Str, Value)> {
        self.members.next_back().map(taken)
    }
}

impl ExactSizeIterator for ObjectIntoIter {}

impl FusedIterator for ObjectIntoIter {}

impl IntoIterator for Object {
    type Item = (Str, Value);
    type IntoIter = ObjectIntoIter;

    fn into_iter(self) -> ObjectIntoIter {
        ObjectIntoIter {
            members: self.members.into_parts(),
        }
    }
}

impl<'a> IntoIterator for &'a Object {
    type Item = (&'a str, &'a Value);
    type IntoIter = ObjectIter<'a>;

    fn into_iter(self) -> ObjectIter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Object {
    type Item = (&'a str, &'a mut Value);
    type IntoIter = ObjectIterMut<'a>;

    fn into_iter(self) -> ObjectIterMut<'a> {
        self.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use crate::value::{Object, Value};
    use alloc::{format, string::String, vec::Vec};

    /// Three members, two of which share a key.
    fn object() -> Object {
        [("a", "1"), ("b", "2"), ("a", "3")].into_iter().collect()
    }

    /// The members as strings.
    fn pairs<'a>(members: impl Iterator<Item = (&'a str, &'a Value)>) -> Vec<(&'a str, &'a str)> {
        members.filter_map(|(key, value)| Some((key, value.as_str()?))).collect()
    }

    #[test]
    fn members_come_in_order_and_from_both_ends() {
        let object = object();
        assert_eq!(pairs(object.iter()), [("a", "1"), ("b", "2"), ("a", "3")]);
        assert_eq!(pairs(object.iter().rev()), [("a", "3"), ("b", "2"), ("a", "1")]);
        assert_eq!(object.keys().collect::<Vec<_>>(), ["a", "b", "a"]);
        assert_eq!(object.values().rev().filter_map(Value::as_str).collect::<Vec<_>>(), ["3", "2", "1"]);
        assert_eq!((object.iter().len(), object.keys().len(), object.values().len()), (3, 3, 3));
    }

    #[test]
    fn get_all_finds_every_member_with_the_key() {
        let object = object();
        assert_eq!(object.get_all("a").filter_map(Value::as_str).collect::<Vec<_>>(), ["1", "3"]);
        assert_eq!(object.get_all("c").count(), 0);
    }

    #[test]
    fn values_change_in_place_and_members_move_out() {
        let mut object = object();
        let mut members = object.iter_mut();
        assert_eq!(members.len(), 3);
        assert!(members.next_back().is_some_and(|(key, _)| key == "a"));
        for (_, value) in members {
            *value = "0".into();
        }
        assert_eq!(pairs(object.iter()), [("a", "0"), ("b", "0"), ("a", "3")]);

        let mut members = object.into_iter();
        assert_eq!(members.len(), 3);
        assert!(members.next_back().is_some_and(|(key, value)| key == "a" && value.as_str() == Some("3")));
        assert_eq!(members.map(|(key, _)| String::from(key)).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn debug_shows_the_values_that_are_left() {
        let mut object = object();
        let mut values = object.values_mut();
        assert!(values.next().is_some_and(|value| value.as_str() == Some("1")));
        assert_eq!(format!("{values:?}"), r#"["2", "3"]"#);
    }
}
