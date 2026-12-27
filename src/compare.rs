//! When two values are the same.
//!
//! `==` and `Hash` go by what a value means, and `is_identical` by what it prints. Each is written once, over
//! [`ValueRef`].
//!
//! Three walks answer the question. None of them recurses or visits a part of a value twice.
//!
//! - `nodes` goes through the node tables of two documents, and settles the common case that both have the same members
//!   in the same order.
//! - `lockstep` goes through any two values, and looks a member up by its key if the order differs. `side` is what it
//!   needs to know about each of them.
//! - `classes` compares objects that repeat a key and in which `lockstep` finds a difference, because their members can
//!   be paired in several ways. `is_identical` never needs it.
//!
//! So a comparison takes linear time, as long as nobody knows the seeds of the hash tables that `classes` and the index
//! of a large object use. `hash` implements `Hash`, and `plain` compares a value with a string, a `bool` or an integer.

mod classes;
mod hash;
mod lockstep;
mod nodes;
mod plain;
mod raw;
mod side;
#[cfg(test)]
mod tests;

use crate::{
    compare::lockstep::Rule,
    document::Document,
    value::{Array, Object, Value},
    value_ref::{ArrayRef, ObjectRef, ValueRef},
};
use core::hash::{Hash, Hasher};

impl ValueRef<'_> {
    /// Whether both values are the same down to member order and the spelling of numbers. In other words, whether they
    /// print the same text.
    ///
    /// Whitespace and escapes in the source of a [`Document`] don't count. To compare those too, compare the sources.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let price = Document::parse(r#"{"price": 1.50}"#)?;
    /// let spaced = Document::parse(r#"{ "price" : 1.50 }"#)?;
    /// let shorter = Document::parse(r#"{"price": 1.5}"#)?;
    /// assert!(price == shorter);
    /// assert!(price.root().is_identical(&spaced));
    /// assert!(!price.root().is_identical(&shorter));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn is_identical<'b>(self, other: impl Into<ValueRef<'b>>) -> bool {
        let other = other.into();
        nodes::are_same(self, other, Rule::Text) || lockstep::are_same(self, other, Rule::Text, |_, _| false)
    }
}

impl Document {
    /// Whether the document and the other value are the same down to member order and the spelling of numbers. In other
    /// words, whether they print the same text.
    ///
    /// Whitespace and escapes in the [`source`](Document::source) don't count.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let price = Document::parse(r#"{"price": 1.50}"#)?;
    /// assert!(price.is_identical(&Document::parse(r#"{ "price" : 1.50 }"#)?));
    /// assert!(!price.is_identical(&Document::parse(r#"{"price": 1.5}"#)?));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn is_identical<'b>(&self, other: impl Into<ValueRef<'b>>) -> bool {
        self.root().is_identical(other)
    }
}

impl Value {
    /// Whether both values are the same down to member order and the spelling of numbers. In other words, whether they
    /// print the same text.
    ///
    /// ```
    /// use jstrict::{Document, json};
    ///
    /// let point = json!({"x": 1, "y": 2});
    /// let turned = json!({"y": 2, "x": 1});
    /// assert!(point == turned);
    /// assert!(!point.is_identical(&turned));
    /// assert!(point.is_identical(&Document::parse(r#"{ "x": 1, "y": 2 }"#)?));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn is_identical<'b>(&self, other: impl Into<ValueRef<'b>>) -> bool {
        ValueRef::from(self).is_identical(other)
    }
}

/// `==` as in RFC 6902 section 4.6 and JSON Schema 2020-12 core section 4.2.2.
///
/// Numbers are equal if their exact values are, strings if their characters are, and arrays item by item. For objects,
/// the order of members doesn't matter.
///
/// Members with a duplicate key match one to one, which departs from the RFC. The RFC only asks for the same number of
/// members, and that each of them equals some member in the other object. By its letter, `{"a":1,"a":1}` equals
/// `{"a":1,"a":2}` but not the other way round.
impl<'b> PartialEq<ValueRef<'b>> for ValueRef<'_> {
    fn eq(&self, other: &ValueRef<'b>) -> bool {
        nodes::are_same(*self, *other, Rule::Meaning) || lockstep::are_same(*self, *other, Rule::Meaning, classes::are_equal)
    }
}

impl Eq for ValueRef<'_> {}

/// Equal values have equal hashes.
///
/// For an object, this calls [`finish`](Hasher::finish) on `state` before the end and uses the answer as a seed. So if
/// a map's hasher has a random seed, nobody can prepare objects with the same hash in advance.
impl Hash for ValueRef<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash::hash(*self, state);
    }
}

/// `==` between types that convert into a [`ValueRef`], by comparing those.
macro_rules! compares_with {
    ($($left:ty, $right:ty;)*) => {$(
        impl PartialEq<$right> for $left {
            fn eq(&self, other: &$right) -> bool {
                ValueRef::from(self) == ValueRef::from(other)
            }
        }
    )*};
}

compares_with! {
    Value, Value;
    Value, Document;
    Document, Document;
    Document, Value;
    Array, Array;
    Object, Object;
}

/// `==` between a type and a reference to a type that it can already be compared with, in both directions. That way
/// `value.get_required("id")? == json!(7)` needs no `*`, and neither does `items.iter().any(|item| item == json!(7))`
/// for a list of [`ValueRef`].
macro_rules! compares_by_reference {
    ($($left:ty, $right:ty;)*) => {$(
        impl PartialEq<&$right> for $left {
            fn eq(&self, other: &&$right) -> bool {
                *self == **other
            }
        }

        impl PartialEq<$left> for &$right {
            fn eq(&self, other: &$left) -> bool {
                **self == *other
            }
        }
    )*};
}

compares_by_reference! {
    Value, Value;
    Value, Document;
    Document, Value;
    Document, Document;
    ValueRef<'_>, Value;
    ValueRef<'_>, Document;
    Value, ValueRef<'_>;
    Document, ValueRef<'_>;
    ValueRef<'_>, ValueRef<'_>;
}

/// `==` in both directions between a [`ValueRef`] and what converts into one.
macro_rules! compares_with_a_reference {
    ($($name:ty)*) => {$(
        impl PartialEq<$name> for ValueRef<'_> {
            fn eq(&self, other: &$name) -> bool {
                *self == ValueRef::from(other)
            }
        }

        impl PartialEq<ValueRef<'_>> for $name {
            fn eq(&self, other: &ValueRef<'_>) -> bool {
                other == self
            }
        }
    )*};
}

compares_with_a_reference!(Value Document);

/// `Eq` and `Hash`, through the reference.
macro_rules! hashes_by_reference {
    ($($name:ty)*) => {$(
        impl Eq for $name {}

        impl Hash for $name {
            fn hash<H: Hasher>(&self, state: &mut H) {
                ValueRef::from(self).hash(state);
            }
        }
    )*};
}

hashes_by_reference!(Value Document Array Object);

/// `==` and `Hash` for the references to one kind, through the reference to any kind.
macro_rules! references_compare {
    ($($name:ident)*) => {$(
        impl<'b> PartialEq<$name<'b>> for $name<'_> {
            fn eq(&self, other: &$name<'b>) -> bool {
                ValueRef::from(*self) == ValueRef::from(*other)
            }
        }

        impl Eq for $name<'_> {}

        impl Hash for $name<'_> {
            fn hash<H: Hasher>(&self, state: &mut H) {
                ValueRef::from(*self).hash(state);
            }
        }
    )*};
}

references_compare!(ArrayRef ObjectRef);

/// `==` in both directions between a container and a reference to one.
macro_rules! containers_compare {
    ($($owned:ident, $reference:ident;)*) => {$(
        impl PartialEq<$reference<'_>> for $owned {
            fn eq(&self, other: &$reference<'_>) -> bool {
                $reference::from(self) == *other
            }
        }

        impl PartialEq<$owned> for $reference<'_> {
            fn eq(&self, other: &$owned) -> bool {
                *self == $reference::from(other)
            }
        }
    )*};
}

containers_compare! {
    Array, ArrayRef;
    Object, ObjectRef;
}
