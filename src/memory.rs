//! Allocations that can fail.
//!
//! A text from somebody else decides how many blocks a parse allocates and how large they are. So these functions
//! return an error when there's no memory, where the ones of `Vec` and `Box` end the program. What a parse allocates
//! once and in a fixed size, such as the block of its error, doesn't go through here.

use alloc::{boxed::Box, collections, string::String, vec::Vec};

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

/// Makes space for `length` more bytes. If there isn't enough memory to double the list, it asks for an eighth of it on
/// top of `length`, as [`grow`] does.
pub(crate) fn reserve_bytes(bytes: &mut Vec<u8>, length: usize) -> Result<(), NoMemory> {
    bytes
        .try_reserve(length)
        .or_else(|_| bytes.try_reserve_exact(length.saturating_add(bytes.len() / 8)))?;
    Ok(())
}

/// Like [`reserve_bytes`], for a text.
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

/// Moves `value` into a block of its own.
///
/// In safe code only a list can ask for a block that may not be there, so it's a list of one part. That has the same
/// layout as the part.
pub(crate) fn one<T>(value: T) -> Result<Box<[T; 1]>, NoMemory> {
    let mut one = list(1)?;
    one.push(value);
    one.try_into().map_err(|_| NoMemory)
}
