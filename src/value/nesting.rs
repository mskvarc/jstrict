//! Copies and drops nested values without recursion.
//!
//! A text of a megabyte can nest a million levels, and one call per level would overflow the stack. So a loop goes
//! through the containers. Most of them only hold values without parts, and those are handled on the spot. [`is_deep`]
//! finds the ones that aren't like that. A copy keeps a list of the ones it still has to do, and a drop manages without
//! a list.
//!
//! Arrays and objects copy themselves with [`outline`] and [`fill`]. They call [`release`] when they're dropped, and
//! what the compiler drops after that is at most two levels deep.

#[cfg(test)]
mod tests;

use crate::value::{Array, Object, Value};
use alloc::vec::Vec;

/// A deep container and its copy, which is still empty.
enum Unfilled<'s, 'c> {
    /// An array.
    Array(&'s Array, &'c mut Array),
    /// An object.
    Object(&'s Object, &'c mut Object),
}

/// Whether the value has a container inside that isn't empty.
fn is_deep(value: &Value) -> bool {
    match value {
        Value::Array(array) => array.iter().any(has_parts),
        Value::Object(object) => object.values().any(has_parts),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

/// Whether the value is a container that isn't empty.
fn has_parts(value: &Value) -> bool {
    match value {
        Value::Array(array) => !array.is_empty(),
        Value::Object(object) => !object.is_empty(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

/// Copies the value, but leaves a deep container empty. [`fill`] fills it later.
pub(super) fn outline(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::Bool(bool) => Value::Bool(*bool),
        Value::Number(number) => Value::Number(number.clone()),
        Value::String(string) => Value::String(string.clone()),
        Value::Array(_) if is_deep(value) => Value::Array(Array::new()),
        Value::Array(array) => Value::Array(array.outline()),
        Value::Object(_) if is_deep(value) => Value::Object(Object::new()),
        Value::Object(object) => Value::Object(object.outline()),
    }
}

/// Fills the deep containers among `copies`. Each copy has to be the [`outline`] of the value at the same position in
/// `values`.
pub(super) fn fill<'s, 'c>(values: impl Iterator<Item = &'s Value>, copies: impl Iterator<Item = &'c mut Value>) {
    let mut pending: Vec<_> = unfilled(values, copies).collect();
    while let Some(container) = pending.pop() {
        match container {
            Unfilled::Array(array, copy) => {
                *copy = array.outline();
                pending.extend(unfilled(array.iter(), copy.iter_mut()));
            }
            Unfilled::Object(object, copy) => {
                *copy = object.outline();
                pending.extend(unfilled(object.values(), copy.iter_mut().map(|(_, value)| value)));
            }
        }
    }
}

/// Returns the deep containers among `values`, each with its copy.
fn unfilled<'s, 'c>(values: impl Iterator<Item = &'s Value>, copies: impl Iterator<Item = &'c mut Value>) -> impl Iterator<Item = Unfilled<'s, 'c>> {
    let deep = values.zip(copies).filter(|(value, _)| is_deep(value));
    deep.filter_map(|(value, copy)| match value {
        Value::Array(array) => Some(Unfilled::Array(array, copy.as_array_mut()?)),
        Value::Object(object) => Some(Unfilled::Object(object, copy.as_object_mut()?)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    })
}

/// Drops the deep containers among `values`. What's left in their place isn't deep.
///
/// This never allocates, because a parse that has run out of memory drops the values it has so far. A container that
/// has to wait is stored inside one of its own parts, in a slot that was emptied before. Each step drops a part, enters
/// a container or comes back from one, so the time is linear in the number of parts.
pub(super) fn release<'v>(values: impl Iterator<Item = &'v mut Value>) {
    for value in values {
        while is_deep(value) {
            let mut container = value.take();
            if let Some(first) = first_part(&mut container) {
                *value = first.take();
            }
            drop_behind_first(container);
        }
    }
}

/// Drops a container whose first part is `null`, and everything in it.
///
/// The parts of a container are dropped from the last one on, and during that time its first part holds the container
/// that it was in. What used to be the first part has moved to the slot that the container had there.
fn drop_behind_first(mut container: Value) {
    loop {
        let Some(last) = later_part(&mut container) else {
            match first_part(&mut container).map(Value::take) {
                Some(Value::Null) | None => return,
                Some(around) => container = around,
            }
            continue;
        };
        if is_deep(last) {
            let mut inner = last.take();
            if let Some(first) = first_part(&mut inner) {
                *last = first.take();
                *first = container;
                container = inner;
            }
        } else if let Some(array) = container.as_array_mut() {
            array.pop();
        } else if let Some(object) = container.as_object_mut() {
            object.drop_last();
        }
    }
}

/// Returns the first part of a container.
fn first_part(container: &mut Value) -> Option<&mut Value> {
    match container {
        Value::Array(array) => array.first_mut(),
        Value::Object(object) => object.iter_mut().next().map(|(_, value)| value),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    }
}

/// Returns the last part of a container that has more than one.
fn later_part(container: &mut Value) -> Option<&mut Value> {
    match container {
        Value::Array(array) => array.iter_mut().skip(1).next_back(),
        Value::Object(object) => object.iter_mut().skip(1).next_back().map(|(_, value)| value),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    }
}
