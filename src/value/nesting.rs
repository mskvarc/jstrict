//! Copies and drops nested values without recursion.
//!
//! A text of a megabyte can nest a million levels, and one call per level would overflow the stack. So a loop goes
//! through the containers. Most of them only hold values without parts, and those are handled on the spot. [`is_deep`]
//! finds the ones that aren't like that. A copy keeps a list of the ones it still has to do, and a drop manages without
//! a list.
//!
//! Arrays and objects call [`release`] when they're dropped, and what the compiler drops after that is at most two
//! levels deep. A frozen container has nothing to drop inside.

#[cfg(test)]
mod tests;

use crate::{
    kind::Container,
    memory::{self, NoMemory},
    value::{Array, Member, Object, Room, Value, ValueBuilder},
};
use alloc::{
    alloc::{Layout, handle_alloc_error},
    vec::Vec,
};
use core::{mem, slice};

/// Whether the value has a container inside that has to be dropped by itself.
fn is_deep(value: &Value) -> bool {
    match value {
        Value::Array(array) if array.list().is_frozen() => false,
        Value::Object(object) if object.list().is_frozen() => false,
        Value::Array(array) => array.iter().any(has_parts),
        Value::Object(object) => object.values().any(has_parts),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

/// Whether the value is a container with parts that own something.
fn has_parts(value: &Value) -> bool {
    match value {
        Value::Array(array) => !array.is_empty() && !array.list().is_frozen(),
        Value::Object(object) => !object.is_empty() && !object.list().is_frozen(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

/// Copies an array.
///
/// A frozen one is shared, unless it's small against the block that it would keep alive. A copy without containers
/// inside gets a list of its own, and any other copy a block.
pub(super) fn clone_array(array: &Array) -> Array {
    if array.is_empty() {
        return Array::new();
    }
    if !array.list().is_small()
        && let Some(shared) = array.share()
    {
        return shared;
    }
    if let Some(copy) = array.copy_of_flat_items() {
        return copy;
    }
    match copy(Open::Items(array.iter()), array.list().size_of_copy()) {
        Value::Array(copy) => copy,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Object(_) => Array::new(),
    }
}

/// Copies an object, as [`clone_array`] copies an array.
pub(super) fn clone_object(object: &Object) -> Object {
    if object.is_empty() {
        return Object::new();
    }
    if !object.list().is_small()
        && let Some(shared) = object.share()
    {
        return shared;
    }
    if let Some(copy) = object.copy_of_flat_members() {
        return copy;
    }
    match copy(Open::Members(object.as_slice().iter()), object.list().size_of_copy()) {
        Value::Object(copy) => copy,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => Object::new(),
    }
}

/// The remaining parts of a container that is being copied.
enum Open<'v> {
    /// The items of an array.
    Items(slice::Iter<'v, Value>),
    /// The members of an object.
    Members(slice::Iter<'v, Member>),
}

/// Copies a container and everything in it, about `size` bytes, into a block. Ends the program if there's no memory, as a `Vec` does.
fn copy(container: Open<'_>, size: usize) -> Value {
    try_copy(container, size).unwrap_or_else(|NoMemory| handle_alloc_error(Layout::new::<Value>()))
}

/// Copies a container and everything in it, about `size` bytes, into a block.
fn try_copy(container: Open<'_>, size: usize) -> Result<Value, NoMemory> {
    let mut room = Room::new();
    let mut builder = ValueBuilder::for_copy(size, &mut room);
    let mut around = Vec::new();
    let mut open = container;
    open_copy(&mut builder, &open)?;
    loop {
        let value = match &mut open {
            Open::Items(items) => items.next(),
            Open::Members(members) => match members.next() {
                Some(member) => {
                    builder.copy_of_key(member.key())?;
                    Some(member.value())
                }
                None => None,
            },
        };
        let inner = match value {
            Some(Value::Null) => {
                builder.null(0)?;
                continue;
            }
            Some(Value::Bool(bool)) => {
                builder.bool(*bool, 0)?;
                continue;
            }
            Some(text @ (Value::Number(_) | Value::String(_))) => {
                builder.copy_of_text(text)?;
                continue;
            }
            Some(Value::Array(array)) => Open::Items(array.iter()),
            Some(Value::Object(object)) => Open::Members(object.as_slice().iter()),
            None => {
                builder.close(0)?;
                match around.pop() {
                    Some(container) => open = container,
                    None => return builder.finish().ok_or(NoMemory),
                }
                continue;
            }
        };
        open_copy(&mut builder, &inner)?;
        memory::push(&mut around, mem::replace(&mut open, inner))?;
    }
}

/// Opens the copy of a container.
fn open_copy(builder: &mut ValueBuilder<'_>, container: &Open<'_>) -> Result<(), NoMemory> {
    match container {
        Open::Items(_) => builder.open(Container::Array, 0),
        Open::Members(_) => builder.open(Container::Object, 0),
    }
}

/// Drops the deep containers among `values`. What's left in their place isn't deep.
///
/// This never allocates, because a parse that has run out of memory drops the values it has so far. A container that
/// has to wait is stored inside one of its own parts, in a slot that was emptied before. Each step drops a part, enters
/// a container or comes back from one, so the time is linear in the number of parts.
pub(super) fn release<'v>(values: impl Iterator<Item = &'v mut Value>) {
    for value in values {
        while is_deep(value) {
            let mut container = mem::take(value);
            if let Some(first) = first_part(&mut container) {
                *value = mem::take(first);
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
            match first_part(&mut container).map(mem::take) {
                Some(Value::Null) | None => return,
                Some(around) => container = around,
            }
            continue;
        };
        if is_deep(last) {
            let mut inner = mem::take(last);
            if let Some(first) = first_part(&mut inner) {
                *last = mem::take(first);
                *first = container;
                container = inner;
            }
        } else if let Some(array) = container.as_array_mut() {
            array.drop_last();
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
