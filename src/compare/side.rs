//! A value in a walk, such as one of the two that go side by side.
//!
//! A [`ValueRef`] refers either to a [`Value`] or to a node of a document, and a walk has to ask which one it is for
//! every part. All parts of a [`Value`] are values too, so the walk is also compiled for those alone, where there's
//! nothing to ask. Their texts are compared as they're stored, which takes three words for a short one and doesn't
//! look at its length.

use crate::{
    compare::lockstep::Rule,
    number::{Number, NumberBuf},
    same_text::is_same,
    value::{Matches, Object, ObjectMembers, Str, Value},
    value_ref::{ArrayRefIter, ObjectRef, ObjectRefIter, Target, ValueRef, View},
};
use core::{hash::Hash, slice};

/// A value whose parts have the same type as the value itself.
pub(super) trait Side<'a>: Copy {
    /// A string or a key.
    type Text: Copy + Hash;
    /// A number.
    type Number: Copy + Hash;
    /// Iterates over the items of an array.
    type Items: ExactSizeIterator<Item = Self>;
    /// A reference to an object.
    type Object: Copy + Into<ObjectRef<'a>>;
    /// Iterates over the members of an object, as pairs of key and value.
    type Members: ExactSizeIterator<Item = (Self::Text, Self)>;

    /// Takes the value apart.
    fn part(self) -> Part<'a, Self>;

    /// Whether both values are spelled alike and have no parts, or have the same ones in the same place. That settles
    /// nearly every pair without a call. If not, they can still be the same.
    fn is_same_leaf(self, other: Self) -> bool;

    /// Looks up the members of `object` with the key `key`.
    fn matches(object: Self::Object, key: Self::Text) -> Matches<Self>;

    /// Whether two strings or two keys are the same.
    fn is_same_text(left: Self::Text, right: Self::Text) -> bool;

    /// Whether two numbers are the same by `rule`.
    fn is_same_number(left: Self::Number, right: Self::Number, rule: Rule) -> bool;
}

/// A value taken apart.
pub(super) enum Part<'a, S: Side<'a>> {
    /// The literal `null`.
    Null,
    /// The literal `true` or `false`.
    Bool(bool),
    /// A number.
    Number(S::Number),
    /// A string.
    String(S::Text),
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
            Target::Object(object) => Some(Part::Object(object, object.members())),
            Target::Node(_) => None,
        }
    }
}

impl<'a> Side<'a> for &'a Value {
    type Text = &'a Str;
    type Number = &'a NumberBuf;
    type Items = slice::Iter<'a, Value>;
    type Object = &'a Object;
    type Members = ObjectMembers<'a>;

    #[inline]
    fn part(self) -> Part<'a, &'a Value> {
        match self {
            Value::Null => Part::Null,
            Value::Bool(bool) => Part::Bool(*bool),
            Value::Number(number) => Part::Number(number),
            Value::String(string) => Part::String(string),
            Value::Array(array) => Part::Array(array.iter()),
            Value::Object(object) => Part::Object(object, object.members()),
        }
    }

    #[expect(
        clippy::inline_always,
        reason = "the loop of the walk runs this for every pair, and a call takes longer than it does"
    )]
    #[inline(always)]
    fn is_same_leaf(self, other: &Value) -> bool {
        match (self, other) {
            (Value::String(left), Value::String(right)) => left == right,
            (Value::Number(left), Value::Number(right)) => left.is_spelled_like(right),
            (Value::Bool(left), Value::Bool(right)) => left == right,
            (Value::Null, Value::Null) => true,
            (Value::Array(left), Value::Array(right)) => left.is_same_place(right),
            (Value::Object(left), Value::Object(right)) => left.is_same_place(right),
            (Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) | Value::Object(_), _) => false,
        }
    }

    fn matches(object: &'a Object, key: &Str) -> Matches<&'a Value> {
        object.matches(key)
    }

    #[inline]
    fn is_same_text(left: &Str, right: &Str) -> bool {
        left == right
    }

    #[inline]
    fn is_same_number(left: &NumberBuf, right: &NumberBuf, rule: Rule) -> bool {
        left.is_spelled_like(right) || rule == Rule::Meaning && left == right
    }
}

impl<'a> Side<'a> for ValueRef<'a> {
    type Text = &'a str;
    type Number = &'a Number;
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

    /// Leaves the answer to [`part`](Side::part), because asking a node for its kind twice would take longer.
    #[inline]
    fn is_same_leaf(self, _: ValueRef<'a>) -> bool {
        false
    }

    fn matches(object: ObjectRef<'a>, key: &str) -> Matches<ValueRef<'a>> {
        object.matches(key)
    }

    #[inline]
    fn is_same_text(left: &str, right: &str) -> bool {
        is_same(left, right)
    }

    #[inline]
    fn is_same_number(left: &Number, right: &Number, rule: Rule) -> bool {
        rule.is_same_number(left, right)
    }
}
