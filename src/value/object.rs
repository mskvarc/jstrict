//! The object of a value.
//!
//! `members` stores the members and their index. `lookup` has the methods that find a member by key, `edit` the ones
//! that change the object, and `iter` the iterators.

mod edit;
mod iter;
mod lookup;
mod members;

pub use crate::value::object::iter::{ObjectGetAll, ObjectIntoIter, ObjectIter, ObjectIterMut, ObjectKeys, ObjectValues, ObjectValuesMut};
pub(crate) use crate::value::object::{iter::ObjectMembers, members::Matches};

use crate::{
    memory::NoMemory,
    value::{Str, Value, object::members::Members},
};
use alloc::vec::Vec;

/// The members of a JSON object, in order.
///
/// An object keeps its members in the order of the source. It can hold a key more than once, because RFC 8259 section 4
/// only recommends that keys are unique. That's why there's no plain `get`. The name of each lookup says what it does
/// with a duplicate key.
///
/// | Lookup | No member | One | Several |
/// | --- | --- | --- | --- |
/// | [`get_required`](Object::get_required) | error | the value | error |
/// | [`get_optional`](Object::get_optional) | `None` | the value | error |
/// | [`get_last`](Object::get_last) | `None` | the value | the last value, which is what most parsers give you |
/// | [`get_all`](Object::get_all) | nothing | the value | every value, in order |
///
/// [`read_required`](Object::read_required) and [`read_optional`](Object::read_optional) do the same as the first two
/// and then convert the value into a Rust type. There's no plain `remove` either:
/// [`remove_required`](Object::remove_required), [`remove_optional`](Object::remove_optional) and
/// [`remove_all`](Object::remove_all) remove a member by the same rules.
///
/// If you don't want duplicates at all, parse with
/// [`ParseOptions::reject_duplicate_keys`](crate::ParseOptions::reject_duplicate_keys).
///
/// [`insert`](Object::insert) sets the value of a key and leaves exactly one member with it. [`push`](Object::push),
/// `collect` and `Object::from([(key, value)])` keep every pair, even if a key comes up twice. That's why there's no
/// `extend`. The docs of [`insert`](Object::insert) show how to merge two objects.
///
/// ```
/// use jstrict::Object;
///
/// let mut person = Object::new();
/// person.insert("name", "Ada");
/// person.insert("born", 1815);
/// person.insert("name", "Ada Lovelace");
/// assert_eq!(person.to_string(), r#"{"name":"Ada Lovelace","born":1815}"#);
///
/// let mut lines = String::new();
/// for (key, value) in &person {
///     lines += &format!("{key} = {value}\n");
/// }
/// assert_eq!(lines, "name = \"Ada Lovelace\"\nborn = 1815\n");
/// ```
///
/// `Display` writes compact JSON, and `{:#}` indents it. Other flags have no effect. `==` and `Hash` work as for
/// [`Value`].
#[doc(alias = "Map")]
#[derive(Clone, Default)]
pub struct Object {
    /// The members, in order.
    members: Members,
}

impl Object {
    /// Creates an empty object.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// const NONE: Object = Object::new();
    /// assert!(NONE.is_empty());
    /// ```
    #[must_use]
    pub const fn new() -> Object {
        Object { members: Members::new() }
    }

    /// Creates an empty object with space for at least `capacity` members.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut point = Object::with_capacity(2);
    /// point.push("x", 1);
    /// point.push("y", 2);
    /// assert_eq!(point.len(), 2);
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the space would take more than `isize::MAX` bytes.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Object {
        Object {
            members: Members::from_list(Vec::with_capacity(capacity)),
        }
    }

    /// Returns the number of members, counting every duplicate.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let point = json!({"x": 1, "y": 2});
    /// assert_eq!(point.as_object().map(|point| point.len()), Some(2));
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.as_slice().len()
    }

    /// Whether the object has no members.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// assert!(Object::new().is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.as_slice().is_empty()
    }

    /// Iterates over the keys, in order. A duplicate key comes up every time it occurs.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut point = Object::new();
    /// point.push("y", 2);
    /// point.push("x", 1);
    /// assert_eq!(point.keys().collect::<Vec<_>>(), ["y", "x"]);
    /// ```
    #[must_use]
    pub fn keys(&self) -> ObjectKeys<'_> {
        ObjectKeys::new(self.members.as_slice())
    }

    /// Iterates over the values, in order.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut point = Object::new();
    /// point.push("x", 1);
    /// point.push("y", 2);
    /// let sum: i64 = point
    ///     .values()
    ///     .filter_map(|value| value.as_number()?.to_i64())
    ///     .sum();
    /// assert_eq!(sum, 3);
    /// ```
    #[must_use]
    pub fn values(&self) -> ObjectValues<'_> {
        ObjectValues::new(self.members.as_slice())
    }

    /// Iterates over the members as key and value pairs, in order.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut point = Object::new();
    /// point.push("x", 1);
    /// for (key, value) in point.iter() {
    ///     assert_eq!((key, value.to_string().as_str()), ("x", "1"));
    /// }
    /// ```
    #[must_use]
    pub fn iter(&self) -> ObjectIter<'_> {
        ObjectIter::new(self.members.as_slice())
    }

    /// Iterates over the members as key and value pairs, in order, and lets you change the values.
    ///
    /// To change a key, use [`rename_key`](Object::rename_key).
    ///
    /// ```
    /// use jstrict::{Object, Value};
    ///
    /// let mut person = Object::new();
    /// person.push("born", 1815);
    /// for (_, value) in person.iter_mut() {
    ///     *value = Value::Null;
    /// }
    /// assert_eq!(person.to_string(), r#"{"born":null}"#);
    /// ```
    #[must_use]
    pub fn iter_mut(&mut self) -> ObjectIterMut<'_> {
        ObjectIterMut::new(self.members.as_mut_slice())
    }

    /// Iterates over the members as they're stored, in order.
    #[inline]
    pub(crate) fn members(&self) -> ObjectMembers<'_> {
        ObjectMembers::new(self.members.as_slice())
    }

    /// Iterates over the values, in order, and lets you change them.
    ///
    /// ```
    /// use jstrict::{Array, json};
    ///
    /// let mut tags = json!({"color": "red", "size": ["s", "m"]});
    /// if let Some(tags) = tags.as_object_mut() {
    ///     for tag in tags.values_mut().filter(|tag| tag.as_array().is_none()) {
    ///         *tag = Array::from([tag.take()]).into();
    ///     }
    /// }
    /// assert_eq!(tags, json!({"color": ["red"], "size": ["s", "m"]}));
    /// ```
    #[must_use]
    pub fn values_mut(&mut self) -> ObjectValuesMut<'_> {
        ObjectValuesMut::new(self.iter_mut())
    }

    /// The object with the members of `list`, in order. Fails if the allocation of its index does.
    ///
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX`.
    #[inline]
    pub(super) fn from_members(list: Vec<(Str, Value)>) -> Result<Object, NoMemory> {
        let members = Members::try_from_list(list)?;
        Ok(Object { members })
    }

    /// Drops the last member, for [`release`](crate::value::nesting::release).
    pub(super) fn drop_last(&mut self) {
        self.members.drop_last();
    }

    /// A copy in which every deep container is empty, for [`fill`](crate::value::nesting::fill).
    pub(super) fn outline(&self) -> Object {
        Object {
            members: self.members.outline(),
        }
    }
}

/// Keeps every pair, in order, so if a key comes up twice, the object has it twice. [`Object::insert`] replaces
/// instead.
///
/// # Panics
///
/// Panics if there are more than `u32::MAX` pairs.
impl<K: Into<Str>, V: Into<Value>> FromIterator<(K, V)> for Object {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(members: I) -> Object {
        let list = members.into_iter().map(|(key, value)| (key.into(), value.into())).collect();
        Object {
            members: Members::from_list(list),
        }
    }
}

/// Keeps every pair, in order, so if a key comes up twice, the object has it twice, as with `collect`.
///
/// # Panics
///
/// Panics if there are more than `u32::MAX` pairs.
impl<K: Into<Str>, V: Into<Value>, const N: usize> From<[(K, V); N]> for Object {
    fn from(members: [(K, V); N]) -> Object {
        members.into_iter().collect()
    }
}
