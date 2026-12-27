//! Builds a value from its parts, in the order they have in a text.

#[cfg(test)]
mod tests;

use crate::{
    kind::Container,
    memory::{self, NoMemory},
    value::{Array, Object, Str, Value},
};
use alloc::vec::Vec;

/// The number of text bytes per part in the initial capacity.
const BYTES_PER_PART: usize = 32;

/// The highest initial capacity, in parts. If more of them have to wait, the lists grow.
const PARTS: usize = 32;

/// A value that's still being built.
///
/// The parts of all open containers wait in two lists. When a container ends, its parts are the last ones there, and
/// they move as one block into a list of their own with exactly the size they need. So the parts of a container take
/// one allocation, and nobody has to know how many there are when it starts.
///
/// The methods fail if there's no memory for what they add.
pub(crate) struct ValueBuilder {
    /// The items of the open arrays, and the whole value once it's complete.
    items: Vec<Value>,
    /// The members of the open objects. The last one has `null` until its value arrives.
    members: Vec<(Str, Value)>,
    /// The container that the next value goes into.
    innermost: Open,
    /// The containers around it.
    around: Vec<Open>,
}

/// What the whole value goes into when no container is open. It acts as an array that never ends.
const WHOLE: Open = Open::Array(0);

/// An open container, with the number of parts in the list before its own.
#[derive(Clone, Copy)]
enum Open {
    /// An array, whose items start at this index of the list.
    Array(usize),
    /// An object, whose members start at this index of the list.
    Object(usize),
}

impl ValueBuilder {
    /// Creates a builder without a value, with capacity for some of the parts that a text of `length` bytes may have.
    /// If there's no memory for that, the lists grow from their first part on.
    pub(crate) fn new(length: usize) -> ValueBuilder {
        let parts = (length / BYTES_PER_PART).min(PARTS);
        ValueBuilder {
            items: memory::list(parts).unwrap_or_default(),
            members: memory::list(parts).unwrap_or_default(),
            innermost: WHOLE,
            around: memory::list(parts).unwrap_or_default(),
        }
    }

    /// Starts a member of the open object.
    #[inline]
    pub(crate) fn key(&mut self, key: Str) -> Result<(), NoMemory> {
        memory::push(&mut self.members, (key, Value::Null))
    }

    /// Adds an item to the open array, or sets the value of the last member of the open object.
    #[inline]
    pub(crate) fn value(&mut self, value: Value) -> Result<(), NoMemory> {
        match self.innermost {
            Open::Array(_) => memory::push(&mut self.items, value),
            Open::Object(_) => {
                if let Some((_, last)) = self.members.last_mut() {
                    *last = value;
                }
                Ok(())
            }
        }
    }

    /// Starts an array.
    #[inline]
    pub(crate) fn open_array(&mut self) -> Result<(), NoMemory> {
        self.open(Open::Array(self.items.len()))
    }

    /// Starts an object.
    #[inline]
    pub(crate) fn open_object(&mut self) -> Result<(), NoMemory> {
        self.open(Open::Object(self.members.len()))
    }

    /// Makes `container` the innermost one.
    #[inline]
    fn open(&mut self, container: Open) -> Result<(), NoMemory> {
        memory::push(&mut self.around, self.innermost)?;
        self.innermost = container;
        Ok(())
    }

    /// Ends the innermost array or object, and adds it to the container around it.
    #[inline]
    pub(crate) fn close(&mut self) -> Result<(), NoMemory> {
        let container = match self.innermost {
            Open::Array(start) => Value::Array(Array::from(memory::split_off(&mut self.items, start)?)),
            Open::Object(start) => Value::Object(Object::from_members(memory::split_off(&mut self.members, start)?)?),
        };
        self.innermost = self.around.pop().unwrap_or(WHOLE);
        self.value(container)
    }

    /// Returns the innermost open container and how many parts it has so far, or `None` if no container is open.
    #[inline]
    pub(crate) fn innermost(&self) -> Option<(Container, usize)> {
        self.around.last()?;
        Some(match self.innermost {
            Open::Array(start) => (Container::Array, self.items.len() - start),
            Open::Object(start) => (Container::Object, self.members.len() - start),
        })
    }

    /// Returns the finished value, or `None` if there isn't one.
    pub(crate) fn finish(mut self) -> Option<Value> {
        self.items.pop()
    }
}
