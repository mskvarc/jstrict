//! Allocations that can fail.
//!
//! A text from somebody else decides how many blocks a parse allocates and how large they are. So these functions
//! return an error when there's no memory, where the ones of `Vec` and `Box` end the program. What a parse allocates
//! once and in a fixed size, such as the block of its error, doesn't go through here.

use alloc::{boxed::Box, collections, string::String, vec::Vec};
use core::ops::{Deref, DerefMut};

/// There's no memory for something that a text needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NoMemory;

impl From<collections::TryReserveError> for NoMemory {
    fn from(_: collections::TryReserveError) -> NoMemory {
        NoMemory
    }
}

impl From<hashbrown::TryReserveError> for NoMemory {
    fn from(_: hashbrown::TryReserveError) -> NoMemory {
        NoMemory
    }
}

/// A value in a block of its own.
///
/// It's a `Box` that can be created without ending the program if there's no memory. In safe code that only works for a
/// list, so the block is a list of one part.
#[derive(Clone)]
pub(crate) struct Block<T>(Box<[T; 1]>);

impl<T> Block<T> {
    /// Moves `value` into a block.
    pub(crate) fn new(value: T) -> Block<T> {
        Block(Box::new([value]))
    }

    /// Moves `value` into a block. Fails if there's no memory for one.
    pub(crate) fn try_new(value: T) -> Result<Block<T>, NoMemory> {
        let mut one = list(1)?;
        one.push(value);
        one.try_into().map(Block).map_err(|_| NoMemory)
    }

    /// Returns the block itself, for a holder that keeps it behind a pointer.
    pub(crate) fn into_box(self) -> Box<[T; 1]> {
        self.0
    }
}

impl<T> Deref for Block<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        let [value] = &*self.0;
        value
    }
}

impl<T> DerefMut for Block<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        let [value] = &mut *self.0;
        value
    }
}

/// Creates an empty list with space for exactly `count` parts.
#[inline]
pub(crate) fn list<T>(count: usize) -> Result<Vec<T>, NoMemory> {
    let mut list = Vec::new();
    list.try_reserve_exact(count)?;
    Ok(list)
}

/// Adds `part` to `list`. Fails if the list has to grow and there's no memory for it.
#[inline]
pub(crate) fn push<T>(list: &mut Vec<T>, part: T) -> Result<(), NoMemory> {
    make_room(list)?;
    list.push(part);
    Ok(())
}

/// Makes sure that there's space for one more part in `list`. Fails if it has to grow and there's no memory for it.
#[inline]
pub(crate) fn make_room<T>(list: &mut Vec<T>) -> Result<(), NoMemory> {
    if list.len() == list.capacity() {
        grow(list)?;
    }
    Ok(())
}

/// Makes space for more parts. Kept out of line, because it's rare.
///
/// Doubling the list can take more memory than there is, even if the next part would still fit. So the second try only
/// asks for an eighth more. That's still a share of the list, so all the copies together take time linear in its
/// length.
#[cold]
#[inline(never)]
fn grow<T>(list: &mut Vec<T>) -> Result<(), NoMemory> {
    list.try_reserve(1).or_else(|_| list.try_reserve_exact(list.len() / 8 + 1))?;
    Ok(())
}

/// Makes space for `length` more bytes in `text`. If there isn't enough memory to double the text, it asks for an
/// eighth of the text on top of `length`, as [`grow`] does.
#[inline]
pub(crate) fn reserve(text: &mut String, length: usize) -> Result<(), NoMemory> {
    text.try_reserve(length)
        .or_else(|_| text.try_reserve_exact(length.saturating_add(text.len() / 8)))?;
    Ok(())
}

/// Copies `text` into a buffer with space for `spare` more bytes.
#[inline]
pub(crate) fn copy(text: &str, spare: usize) -> Result<String, NoMemory> {
    let mut copy = String::new();
    copy.try_reserve_exact(text.len().saturating_add(spare))?;
    copy.push_str(text);
    Ok(copy)
}

/// Copies `text` into a block of exactly its size.
#[inline]
pub(crate) fn boxed(text: &str) -> Result<Box<str>, NoMemory> {
    copy(text, 0).map(String::into_boxed_str)
}

/// Moves the parts from `start` on out of `parts` and into a list of their own, which has no spare capacity.
#[inline]
pub(crate) fn split_off<T>(parts: &mut Vec<T>, start: usize) -> Result<Vec<T>, NoMemory> {
    let mut own = list(parts.len() - start)?;
    own.extend(parts.drain(start..));
    Ok(own)
}
