//! One way to read documents and values alike.
//!
//! [`ValueRef`] is a reference to a node of a [`Document`] or to a [`Value`]. `view` takes it apart into the references
//! of `array` and `object`, whose iterators are in `iter`. `walk` visits everything in a value. A `member` is a key and
//! a value with their locations. `location` says where a value is in its source, and `lookup` finds members by key.
//! `pointer` follows a JSON Pointer, and `one_or_many` treats a value without brackets as a list of one. `conversion` turns a reference into a Rust type or says why it can't, and `read`
//! does the lookup and the conversion in one step. `to_value` copies what's behind a reference into a value.

mod array;
mod conversion;
mod iter;
mod location;
mod lookup;
mod member;
mod object;
mod one_or_many;
mod packed;
mod pointer;
mod read;
mod to_value;
mod view;
mod walk;

pub(crate) use crate::value_ref::to_value::value_of_nodes;
pub use crate::value_ref::{
    array::ArrayRef,
    iter::{ArrayRefIter, ObjectRefDuplicates, ObjectRefGetAll, ObjectRefIter, ObjectRefKeys, ObjectRefMembers, ObjectRefValues},
    member::Member,
    object::ObjectRef,
    one_or_many::ValueRefOneOrMany,
    view::View,
    walk::ValueRefWalk,
};

use crate::{
    document::{Document, NodeRef, ROOT},
    kind::Kind,
    number::Number,
    value::{Array, Object, Value},
    value_ref::packed::Packed,
};

/// A reference to a JSON value, either in a [`Document`] or in a [`Value`].
///
/// It's as cheap to pass around as a `&str`. Let the functions that read your JSON take `impl Into<ValueRef<'a>>`. Then
/// you can call them with a `&Document`, a `&Value`, a `&Array`, a `&Object` or another reference:
///
/// ```
/// use jstrict::{Document, ValueRef, json};
///
/// fn name<'a>(person: impl Into<ValueRef<'a>>) -> Option<&'a str> {
///     person.into().as_object()?.get_last("name")?.as_str()
/// }
///
/// assert_eq!(name(&json!({"name": "Ada"})), Some("Ada"));
/// assert_eq!(name(&Document::parse(r#"{"name": "Grace"}"#)?), Some("Grace"));
/// # Ok::<(), jstrict::ParseError>(())
/// ```
///
/// # Ways to read
///
/// - [`read_required`](ValueRef::read_required) and [`read_optional`](ValueRef::read_optional) read a member of an
///   object into a Rust type. The error is a [`ShapeError`](crate::ShapeError), which says what was expected, and at
///   which line and column.
/// - [`get_required`](ValueRef::get_required) and [`get_optional`](ValueRef::get_optional) return the JSON of a member,
///   with the same error, and `TryFrom` turns that into a Rust type. The `get_` methods return JSON, where `null` is a
///   value like any other. The `read_` methods return a Rust type, where `null` is `None`.
/// - The `as_` methods return an `Option`, for `let ... else` and for functions that return an `Option` themselves, as
///   above.
/// - [`pointer`](ValueRef::pointer) follows a JSON Pointer such as `/items/0/price`.
/// - [`view`](ValueRef::view) returns an enum to match on, for code that handles every kind.
/// - [`walk`](ValueRef::walk) visits the value and everything in it, at any depth, and knows the paths.
///
/// ```
/// use jstrict::{Document, ShapeError, ValueRef};
///
/// struct Sensor {
///     name: String,
///     port: u16,
///     unit: Option<String>,
/// }
///
/// fn sensor<'a>(json: impl Into<ValueRef<'a>>) -> Result<Sensor, ShapeError> {
///     let json = json.into();
///     Ok(Sensor {
///         name: json.read_required("name")?,
///         port: json.read_required("port")?,
///         unit: json.read_optional("unit")?,
///     })
/// }
///
/// let doc = Document::parse("{\n  \"name\": \"roof\",\n  \"port\": 70000\n}")?;
/// if let Err(error) = sensor(&doc) {
///     assert_eq!(
///         error.to_string(),
///         "expected a number that fits u16, found 70000 at line 3, column 11"
///     );
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
///
/// You can use `TryFrom`, and with it the `read_` methods, for these Rust types:
///
/// - `bool`, `&str`, `String`, `Cow<str>`, [`Str`](crate::Str), `&Number` and [`NumberBuf`](crate::NumberBuf)
/// - every integer type. They accept `1.0` but not `1.5`
/// - `f64` and `f32`, which round to the nearest float. Asking for a float type means asking for that, so the only
///   error is a number past its range. [`Number::to_f64`] tells you whether the float loses a digit
/// - [`ArrayRef`] and [`ObjectRef`], and [`Array`] and [`Object`] as a copy
/// - `Vec` for an array, and `BTreeMap` or, with the `std` feature, `HashMap` for an object without duplicate keys. The
///   items and values can be of any other type in this list or of your own, as in `Vec<String>`. Use [`Value`] or
///   `ValueRef` there to accept any JSON
/// - `Option` of any of these or of a [`Value`], which is `None` for `null`
///
/// `Display` writes compact JSON, and `{:#}` indents it. Other flags have no effect. `==` and `Hash` work as for
/// [`Value`]. It's safe to keep references in a set, although clippy warns about it. The docs of [`Document`] explain
/// why, and how to turn the warning off.
#[derive(Clone, Copy)]
pub struct ValueRef<'a> {
    /// What it refers to.
    packed: Packed<'a>,
}

/// What a [`ValueRef`] refers to.
#[derive(Clone, Copy)]
pub(crate) enum Target<'a> {
    /// A value.
    Value(&'a Value),
    /// An array that isn't in a [`Value`].
    Array(&'a Array),
    /// An object that isn't in a [`Value`].
    Object(&'a Object),
    /// A part of a document.
    Node(NodeRef<'a>),
}

impl Document {
    /// Returns the value of the whole text.
    ///
    /// ```
    /// use jstrict::{Document, Kind};
    ///
    /// let doc = Document::parse("[1, 2]")?;
    /// assert_eq!(doc.root().kind(), Kind::Array);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[doc(alias = "get_last")]
    #[doc(alias = "get_all")]
    #[doc(alias = "as_object")]
    #[doc(alias = "as_array")]
    #[doc(alias = "as_str")]
    #[doc(alias = "view")]
    #[doc(alias = "to_value")]
    #[doc(alias = "format")]
    #[doc(alias = "write_to")]
    #[inline]
    #[must_use]
    pub fn root(&self) -> ValueRef<'_> {
        ValueRef::new(Target::Node(NodeRef::new(self, ROOT)))
    }
}

impl<'a> ValueRef<'a> {
    /// A reference to `target`.
    #[inline]
    pub(crate) fn new(target: Target<'a>) -> ValueRef<'a> {
        ValueRef { packed: Packed::new(target) }
    }

    /// What it refers to.
    #[inline]
    pub(crate) fn target(self) -> Target<'a> {
        self.packed.target()
    }

    /// Returns the kind of the value.
    ///
    /// ```
    /// use jstrict::{Document, Kind};
    ///
    /// assert_eq!(Document::parse("-0")?.root().kind(), Kind::Number);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[doc(alias = "is_bool")]
    #[doc(alias = "is_number")]
    #[doc(alias = "is_string")]
    #[doc(alias = "is_array")]
    #[doc(alias = "is_object")]
    #[inline]
    #[must_use]
    pub fn kind(self) -> Kind {
        match self.target() {
            Target::Value(value) => value.kind(),
            Target::Array(_) => Kind::Array,
            Target::Object(_) => Kind::Object,
            Target::Node(node) => node.node().kind().into(),
        }
    }

    /// Whether the value is `null`.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// assert!(Document::parse("null")?.root().is_null());
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn is_null(self) -> bool {
        self.kind() == Kind::Null
    }

    /// Returns the boolean, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// assert_eq!(Document::parse("true")?.root().as_bool(), Some(true));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn as_bool(self) -> Option<bool> {
        match self.view() {
            View::Bool(bool) => Some(bool),
            View::Null | View::Number(_) | View::String(_) | View::Array(_) | View::Object(_) => None,
        }
    }

    /// Returns the number, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("1e3")?;
    /// assert_eq!(
    ///     doc.root().as_number().and_then(|number| number.to_u64()),
    ///     Some(1000)
    /// );
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[doc(alias = "as_i64")]
    #[doc(alias = "as_u64")]
    #[doc(alias = "as_f64")]
    #[inline]
    #[must_use]
    pub fn as_number(self) -> Option<&'a Number> {
        match self.view() {
            View::Number(number) => Some(number),
            View::Null | View::Bool(_) | View::String(_) | View::Array(_) | View::Object(_) => None,
        }
    }

    /// Returns the string without quotes and escapes, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#""caf\u00e9""#)?;
    /// assert_eq!(doc.root().as_str(), Some("café"));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn as_str(self) -> Option<&'a str> {
        match self.view() {
            View::String(string) => Some(string),
            View::Null | View::Bool(_) | View::Number(_) | View::Array(_) | View::Object(_) => None,
        }
    }

    /// Returns the array, or `None` if the value is of another kind.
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
    pub fn as_array(self) -> Option<ArrayRef<'a>> {
        match self.view() {
            View::Array(array) => Some(array),
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) | View::Object(_) => None,
        }
    }

    /// Returns the object, or `None` if the value is of another kind.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"a": 1}"#)?;
    /// assert_eq!(doc.root().as_object().map(|object| object.len()), Some(1));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn as_object(self) -> Option<ObjectRef<'a>> {
        match self.view() {
            View::Object(object) => Some(object),
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) | View::Array(_) => None,
        }
    }
}

/// Copies the reference, so that you can pass the `&ValueRef` you get from an iterator to a function that takes any
/// kind of JSON.
///
/// The copy lives as long as the borrow, as with a `&Value`, so `for<'a> &'a T: Into<ValueRef<'a>>` holds for a
/// `ValueRef` too. If you need it to live as long as the document or value it came from, use `*item`.
///
/// ```
/// use jstrict::{Document, ValueRef, canonical};
///
/// let doc = Document::parse("[1.0, {}]")?;
/// let items: Vec<ValueRef> = doc.root().try_into()?;
/// let texts = items
///     .iter()
///     .map(canonical::to_string)
///     .collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(texts, ["1", "{}"]);
/// # Ok::<(), jstrict::Error>(())
/// ```
impl<'a> From<&'a ValueRef<'_>> for ValueRef<'a> {
    #[inline]
    fn from(value: &'a ValueRef<'_>) -> ValueRef<'a> {
        *value
    }
}

impl<'a> From<&'a Document> for ValueRef<'a> {
    #[inline]
    fn from(document: &'a Document) -> ValueRef<'a> {
        document.root()
    }
}

impl<'a> From<&'a Value> for ValueRef<'a> {
    #[inline]
    fn from(value: &'a Value) -> ValueRef<'a> {
        ValueRef::new(Target::Value(value))
    }
}

impl<'a> From<&'a Array> for ValueRef<'a> {
    #[inline]
    fn from(array: &'a Array) -> ValueRef<'a> {
        ValueRef::new(Target::Array(array))
    }
}

impl<'a> From<&'a Object> for ValueRef<'a> {
    #[inline]
    fn from(object: &'a Object) -> ValueRef<'a> {
        ValueRef::new(Target::Object(object))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        kind::Kind,
        value::{Array, Object, Value},
        value_ref::ValueRef,
    };

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_reference_is_as_small_as_a_str() {
        assert_eq!(size_of::<ValueRef<'_>>(), 16);
    }

    #[test]
    fn a_reference_has_the_kind_of_what_it_stands_for() {
        for value in [Value::Null, true.into(), 1.into(), "a".into(), Array::new().into(), Object::new().into()] {
            assert_eq!(ValueRef::from(&value).kind(), value.kind());
        }
        assert_eq!(ValueRef::from(&Array::new()).kind(), Kind::Array);
        assert_eq!(ValueRef::from(&Object::new()).kind(), Kind::Object);
    }
}
