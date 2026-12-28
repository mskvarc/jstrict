//! The value that owns its data and can be changed.
//!
//! [`Value`] is one of the six kinds of JSON. Its parts are [`Str`], [`NumberBuf`], [`Array`] and [`Object`], and each
//! keeps its storage to itself. `conversion` makes values from Rust types, and `builder` from their parts in the order
//! of a text. `lookup` finds members in a value that has to be an object, and `pointer` follows a JSON Pointer. `sort`
//! sorts the keys at every depth, and `nesting` copies and drops values of any depth.

mod array;
mod builder;
mod conversion;
mod list;
mod lookup;
mod nesting;
mod object;
mod pointer;
mod sort;
mod str;
mod unshared;

pub use crate::value::{
    array::{Array, ArrayIntoIter},
    object::{Object, ObjectGetAll, ObjectIntoIter, ObjectIter, ObjectIterMut, ObjectKeys, ObjectValues, ObjectValuesMut},
    str::Str,
};
pub(crate) use crate::value::{
    builder::{Room, ValueBuilder},
    object::{Matches, Member, ObjectMembers},
};

use crate::{
    kind::Kind,
    number::{Number, NumberBuf},
    value::list::Part,
};
use core::mem;

/// A JSON value that owns its data and can be changed.
///
/// You get one from a text with [`Value::parse`], from a literal with [`json!`](crate::json), or with `From` from Rust
/// types and parts of a [`Document`](crate::Document). `From` copies whatever is behind a reference.
///
/// ```
/// use jstrict::{Error, Value, json};
///
/// let mut order = Value::parse(r#"{"id": 7, "total": 10.50, "address": {"city": "Turin"}}"#)?;
/// *order.get_required_mut("id")? = 8.into();
/// *order.get_required_mut("address")?.get_required_mut("city")? = "Milan".into();
/// assert_eq!(order.to_string(), r#"{"id":8,"total":10.50,"address":{"city":"Milan"}}"#);
/// assert_eq!(order, json!({"total": 10.5, "address": {"city": "Milan"}, "id": 8}));
/// # Ok::<(), Error>(())
/// ```
///
/// # Reading and changing
///
/// The `as_` methods, the lookups by key and [`walk`](Value::walk) work as on a [`ValueRef`](crate::ValueRef). You can
/// match on the enum directly, where a reference has [`view`](crate::ValueRef::view), and `clone` copies a part, where
/// a reference has [`to_value`](crate::ValueRef::to_value). A value doesn't know what text it came from, so it has no
/// `source`, `raw`, `span` or `location`.
///
/// There's no `value["key"]`, because it would have to panic or return `null` for a missing key. Use
/// [`read_required`](Value::read_required) and [`read_optional`](Value::read_optional) to read a member into a Rust
/// type. [`get_required`](Value::get_required) steps into an object one key at a time, and
/// [`get_required_mut`](Value::get_required_mut) does the same if you want to change what's there.
///
/// `TryFrom` turns a `&Value` into a Rust type, and a `Value` into its [`Array`], [`Object`], [`Str`] or [`NumberBuf`]
/// without copying. If the value is of another kind, it's dropped, and the error says which kind it was. Match on the
/// value if you want to keep it.
///
/// An error about a `Value` can't say where the value is. If a person is going to read the errors, parse the text into
/// a [`Document`](crate::Document).
///
/// Both types are `Send` and `Sync`, so threads can read the same one through an `Arc`, without a lock.
///
/// # Writing and comparing
///
/// `Display` writes compact JSON, and `{:#}` indents it. Other flags have no effect.
///
/// `==` is the equality of RFC 6902 section 4.6 and JSON Schema 2020-12 core section 4.2.2, so member order and the
/// spelling of numbers don't matter. It departs from the RFC in one point: members with a duplicate key match one to
/// one. By the letter of the RFC, `{"a":1,"a":1}` equals `{"a":1,"a":2}` but not the other way round.
/// [`is_identical`](Value::is_identical) also compares order and spelling.
///
/// You can compare with a `bool` or an integer on the right, as in `order.get_required("id")? == 7`, and with a string
/// on either side. That compares the contents of a JSON string and doesn't parse anything. So `value == "[]"` asks for
/// a string of two brackets, and `value.to_string() == "[]"` for an empty array.
///
/// ```
/// use jstrict::json;
///
/// let list = json!([]);
/// assert_eq!(list.to_string(), "[]");
/// assert!(list != "[]" && json!("[]") == "[]");
/// ```
///
/// You can't compare with a float, because the decimal `0.1` and the float written as `0.1` are two different numbers.
/// Get a float to compare from [`Number::to_f64`] or [`Number::to_f64_rounded`].
///
/// # Memory
///
/// A value that was parsed keeps its strings, arrays and objects in one piece of memory, and so does a copy of a value
/// with other values inside. That makes parsing and dropping fast, and `clone` takes the same short time for a value of
/// any size, because the copy refers to the same memory until one of the two is changed.
///
/// If you keep a small part of a large value, it doesn't keep the rest in memory. `clone`, [`take`](Value::take), the
/// `remove` methods and `into_iter` give you a part with memory of its own, unless the whole takes less than 16 KB or
/// less than four times the memory of the part. `mem::take` and `mem::replace` can't do that. So a part that you move
/// out of a `&mut Value` with them, or after you have changed something in it, can keep the memory of the whole value.
/// Its `clone` doesn't.
///
/// ```
/// use jstrict::{Array, Value};
///
/// let text = format!(
///     "[{}]",
///     vec![r#"{"name": "Ada", "born": 1815}"#; 1000].join(",")
/// );
/// let mut people = Array::try_from(Value::parse(&text)?)?;
/// let first = people.swap_remove(0);
/// drop(people); // This frees nearly everything.
/// assert_eq!(first.to_string(), r#"{"name":"Ada","born":1815}"#);
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # In other formats
///
/// With the `serde` feature you can convert a value to and from any self-describing serde format, and the same goes for
/// [`Array`], [`Object`], [`Str`] and [`NumberBuf`]. Other formats, such as bincode, can write them but can't read them
/// back, except for a [`Str`].
///
/// - Other formats get the value of a number and not its text: an integer, or an `f64` that represents the same number.
///   If there's no such number, the call fails. `serde_json::from_str(&value.to_string())` doesn't fail there. It
///   rounds, unless `serde_json` has the feature `arbitrary_precision`. A `serde_json::Value` has neither duplicate
///   keys nor the spelling of a number, and it only keeps member order with the feature `preserve_order`.
/// - If the map type of another crate holds each key once, it drops the other members with that key.
/// - A text format rounds a decimal before jstrict sees it, so a value refuses every decimal from one, even `1.5`. That
///   includes a field in a type of yours that such a format reads. Decimals from a binary format are fine.
/// - Other formats can hold a value of up to 128 levels.
#[derive(Default)]
pub enum Value {
    /// The literal `null`, which is also the default.
    #[default]
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, with its text as written.
    Number(NumberBuf),
    /// A string.
    String(Str),
    /// An array.
    Array(Array),
    /// An object, with its members in order.
    Object(Object),
}

impl Value {
    /// Returns the kind of the value.
    ///
    /// ```
    /// use jstrict::{Kind, json};
    ///
    /// assert_eq!(json!([1, 2]).kind(), Kind::Array);
    /// ```
    #[doc(alias = "is_bool")]
    #[doc(alias = "is_number")]
    #[doc(alias = "is_string")]
    #[doc(alias = "is_array")]
    #[doc(alias = "is_object")]
    #[must_use]
    pub const fn kind(&self) -> Kind {
        match self {
            Value::Null => Kind::Null,
            Value::Bool(_) => Kind::Bool,
            Value::Number(_) => Kind::Number,
            Value::String(_) => Kind::String,
            Value::Array(_) => Kind::Array,
            Value::Object(_) => Kind::Object,
        }
    }

    /// Whether the value is `null`.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// assert!(json!(null).is_null());
    /// assert!(!json!(0).is_null());
    /// ```
    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// Returns the boolean, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// assert_eq!(json!(true).as_bool(), Some(true));
    /// assert_eq!(json!("true").as_bool(), None);
    /// ```
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(bool) => Some(*bool),
            Value::Null | Value::Number(_) | Value::String(_) | Value::Array(_) | Value::Object(_) => None,
        }
    }

    /// Returns the number, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let port = json!(8080);
    /// assert_eq!(port.as_number().map(|number| number.as_str()), Some("8080"));
    /// ```
    #[doc(alias = "as_i64")]
    #[doc(alias = "as_u64")]
    #[doc(alias = "as_f64")]
    #[must_use]
    pub fn as_number(&self) -> Option<&Number> {
        match self {
            Value::Number(number) => Some(number),
            Value::Null | Value::Bool(_) | Value::String(_) | Value::Array(_) | Value::Object(_) => None,
        }
    }

    /// Returns the string, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// assert_eq!(json!("Ada").as_str(), Some("Ada"));
    /// assert_eq!(json!(7).as_str(), None);
    /// ```
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(string) => Some(string),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_) => None,
        }
    }

    /// Returns the array, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let tags = json!(["a", "b"]);
    /// assert_eq!(tags.as_array().map(|tags| tags.len()), Some(2));
    /// ```
    #[must_use]
    pub fn as_array(&self) -> Option<&Array> {
        match self {
            Value::Array(array) => Some(array),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Object(_) => None,
        }
    }

    /// Returns the array so that you can change it, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut tags = json!(["a"]);
    /// if let Some(tags) = tags.as_array_mut() {
    ///     tags.push("b");
    /// }
    /// assert_eq!(tags, json!(["a", "b"]));
    /// ```
    #[must_use]
    pub fn as_array_mut(&mut self) -> Option<&mut Array> {
        match self {
            Value::Array(array) => Some(array),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Object(_) => None,
        }
    }

    /// Returns the object, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let person = json!({"name": "Ada"});
    /// assert_eq!(person.as_object().map(|person| person.contains_key("name")), Some(true));
    /// ```
    #[must_use]
    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Value::Object(object) => Some(object),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => None,
        }
    }

    /// Returns the object so that you can change it, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut person = json!({"name": "Ada"});
    /// if let Some(person) = person.as_object_mut() {
    ///     person.insert("born", 1815);
    /// }
    /// assert_eq!(person, json!({"name": "Ada", "born": 1815}));
    /// ```
    #[must_use]
    pub fn as_object_mut(&mut self) -> Option<&mut Object> {
        match self {
            Value::Object(object) => Some(object),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => None,
        }
    }

    /// Takes the value out and leaves `null` in its place.
    ///
    /// A small part of a large value gets [memory of its own](Value#memory).
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut response = json!({"data": [1, 2]});
    /// let data = response.as_object_mut().and_then(|fields| Some(fields.get_last_mut("data")?.take()));
    /// assert_eq!(data, Some(json!([1, 2])));
    /// assert_eq!(response, json!({"data": null}));
    /// ```
    #[must_use = "assign `Value::Null` to drop the value"]
    pub fn take(&mut self) -> Value {
        mem::take(self).settle()
    }

    /// Returns the value as one that lives on its own. If it's small against the block that it would keep alive, that's
    /// a copy.
    #[inline]
    pub(crate) fn settle(self) -> Value {
        let is_small = match &self {
            Value::Null | Value::Bool(_) => false,
            Value::Number(number) => number.text().is_small(),
            Value::String(string) => string.text().is_small(),
            Value::Array(array) => array.list().is_small(),
            Value::Object(object) => object.list().is_small(),
        };
        if is_small { Value::from(&self) } else { self }
    }
}

impl Clone for Value {
    #[inline]
    fn clone(&self) -> Value {
        match self {
            Value::Null => Value::Null,
            Value::Bool(bool) => Value::Bool(*bool),
            Value::Number(number) => Value::Number(number.clone()),
            Value::String(string) => Value::String(string.clone()),
            Value::Array(array) => Value::Array(array.clone()),
            Value::Object(object) => Value::Object(object.clone()),
        }
    }
}

impl Part for Value {
    #[inline]
    fn owners(&self) -> usize {
        match self {
            Value::Null | Value::Bool(_) => 0,
            Value::Number(number) => number.text().owners(),
            Value::String(string) => string.text().owners(),
            Value::Array(array) => usize::from(!array.list().is_heap()),
            Value::Object(object) => usize::from(!object.list().is_heap()),
        }
    }

    #[inline]
    fn is_flat(&self) -> bool {
        match self {
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
            Value::Array(array) => array.is_empty(),
            Value::Object(object) => object.is_empty(),
        }
    }

    #[inline]
    fn is_bare(&self) -> bool {
        match self {
            Value::Null | Value::Bool(_) => true,
            Value::Number(number) => number.text().is_short(),
            Value::String(string) => string.text().is_short(),
            Value::Array(array) => array.list().is_new(),
            Value::Object(object) => object.list().is_new(),
        }
    }

    fn release(parts: &mut [Value]) {
        nesting::release(parts.iter_mut());
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        number::NumberBuf,
        value::{Array, Object, Str, Value},
    };

    /// Every tree pays for these sizes, so they only change on purpose. The three words of a [`Str`] are what lets a
    /// short text stay inline, and a target with 32 bits gives it one more.
    #[test]
    fn a_value_takes_four_words() {
        let words = |size: usize| size / size_of::<usize>();
        let parts = [size_of::<Str>(), size_of::<NumberBuf>(), size_of::<Array>()].map(words);
        let whole = [size_of::<Object>(), size_of::<Value>(), size_of::<Option<Value>>()].map(words);
        let is_wide = size_of::<usize>() == 8;
        assert_eq!(parts, if is_wide { [3, 3, 3] } else { [4, 4, 3] });
        assert_eq!(whole, if is_wide { [4, 4, 4] } else { [5, 6, 6] });
    }

    /// One value of each kind, none of them empty.
    fn one_of_each() -> [Value; 6] {
        let array: Array = [1].into_iter().collect();
        let object: Object = [("a", 1)].into_iter().collect();
        [Value::Null, true.into(), 7.into(), "a".into(), array.into(), object.into()]
    }

    #[test]
    fn each_reading_method_answers_for_its_own_kind_only() {
        assert_eq!(one_of_each().map(|value| value.is_null()), [true, false, false, false, false, false]);
        assert_eq!(one_of_each().map(|value| value.as_bool()), [None, Some(true), None, None, None, None]);
        assert_eq!(
            one_of_each().map(|value| value.as_number().is_some()),
            [false, false, true, false, false, false]
        );
        assert_eq!(one_of_each().map(|value| value.as_str().is_some()), [false, false, false, true, false, false]);
        assert_eq!(one_of_each().map(|value| value.as_array().is_some()), [false, false, false, false, true, false]);
        assert_eq!(
            one_of_each().map(|value| value.as_object().is_some()),
            [false, false, false, false, false, true]
        );
        assert_eq!(Value::from(false).as_bool(), Some(false));
    }

    #[test]
    fn each_method_that_changes_gives_the_payload_itself() {
        let [_, _, _, _, mut array, mut object] = one_of_each();
        assert_eq!(array.as_array_mut().map(|array| array.len()), Some(1));
        assert_eq!(object.as_object_mut().map(|object| object.len()), Some(1));
        assert!(array.as_object_mut().is_none() && object.as_array_mut().is_none());
    }

    #[test]
    fn take_leaves_null() {
        let mut value = Value::from("a");
        assert_eq!(value.take().as_str(), Some("a"));
        assert!(value.is_null());
    }
}
