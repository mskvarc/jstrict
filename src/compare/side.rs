//! One of the two values in a walk side by side.
//!
//! A [`ValueRef`] refers either to a [`Value`] or to a node of a document, and a walk has to ask which one it is for
//! every part. All parts of a [`Value`] are values too, so the walk is also compiled for those alone, where there's
//! nothing to ask.

use crate::{
    number::Number,
    value::{Matches, Object, ObjectIter, Value},
    value_ref::{ArrayRefIter, ObjectRef, ObjectRefIter, Target, ValueRef, View},
};
use core::slice;

/// A value whose parts have the same type as the value itself.
pub(super) trait Side<'a>: Copy {
    /// Iterates over the items of an array.
    type Items: ExactSizeIterator<Item = Self>;
    /// A reference to an object.
    type Object: Copy + Into<ObjectRef<'a>>;
    /// Iterates over the members of an object, as pairs of key and value.
    type Members: ExactSizeIterator<Item = (&'a str, Self)>;

    /// Takes the value apart.
    fn part(self) -> Part<'a, Self>;

    /// Looks up the members of `object` with the key `key`.
    fn matches(object: Self::Object, key: &str) -> Matches<Self>;
}

/// A value taken apart.
pub(super) enum Part<'a, S: Side<'a>> {
    /// The literal `null`.
    Null,
    /// The literal `true` or `false`.
    Bool(bool),
    /// A number.
    Number(&'a Number),
    /// A string.
    String(&'a str),
    /// The items of an array.
    Array(S::Items),
    /// An object and its members.
    Object(S::Object, S::Members),
}

impl<'a> Part<'a, &'a Value> {
    /// Takes a value apart, or returns `None` if it's part of a document.
    pub(super) fn of_a_value(value: ValueRef<'a>) -> Option<Part<'a, &'a Value>> {
        match value.target() {
            Target::Value(value) => Some(value.part()),
            Target::Array(array) => Some(Part::Array(array.iter())),
            Target::Object(object) => Some(Part::Object(object, object.iter())),
            Target::Node(_) => None,
        }
    }
}

impl<'a> Side<'a> for &'a Value {
    type Items = slice::Iter<'a, Value>;
    type Object = &'a Object;
    type Members = ObjectIter<'a>;

    #[inline]
    fn part(self) -> Part<'a, &'a Value> {
        match self {
            Value::Null => Part::Null,
            Value::Bool(bool) => Part::Bool(*bool),
            Value::Number(number) => Part::Number(number),
            Value::String(string) => Part::String(string),
            Value::Array(array) => Part::Array(array.iter()),
            Value::Object(object) => Part::Object(object, object.iter()),
        }
    }

    fn matches(object: &'a Object, key: &str) -> Matches<&'a Value> {
        object.matches(key)
    }
}

impl<'a> Side<'a> for ValueRef<'a> {
    type Items = ArrayRefIter<'a>;
    type Object = ObjectRef<'a>;
    type Members = ObjectRefIter<'a>;

    #[inline]
    fn part(self) -> Part<'a, ValueRef<'a>> {
        match self.view() {
            View::Null => Part::Null,
            View::Bool(bool) => Part::Bool(bool),
            View::Number(number) => Part::Number(number),
            View::String(string) => Part::String(string),
            View::Array(array) => Part::Array(array.iter()),
            View::Object(object) => Part::Object(object, object.iter()),
        }
    }

    fn matches(object: ObjectRef<'a>, key: &str) -> Matches<ValueRef<'a>> {
        object.matches(key)
    }
}
