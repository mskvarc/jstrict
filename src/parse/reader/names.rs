//! The keys of the objects that a [`Reader`](crate::Reader) is inside of, for a caller who doesn't accept duplicates.
//!
//! Most keys of an object look unlike all the others. So each object keeps 64 marks, and a key puts one that depends on
//! a few of its bytes. If the mark isn't there yet, the key is new, and nothing has to be compared. Otherwise the key is
//! compared with the ones before it, or looked up in an index if there are many of them.

use crate::{
    index::Index,
    memory::{self, NoMemory},
    parse::{
        fault::{Fault, FaultKind},
        reader::stop::Stop,
    },
    same_text::is_same,
};
use alloc::{borrow::Cow, vec::Vec};

/// How many keys an object needs to get an index. With fewer, a comparison with each of them takes less time.
const SEARCH_INDEXED_FROM: usize = 16;

/// The keys of the open objects.
#[derive(Default)]
pub(super) struct Names<'a> {
    /// The keys of all of them, those of an outer object first, each with its offset in the text.
    keys: Vec<(Cow<'a, str>, usize)>,
    /// The open objects, outermost first.
    objects: Vec<Object>,
}

/// An open object.
struct Object {
    /// The number of its first key in the list of all keys.
    first: usize,
    /// The marks of its keys, one bit each.
    marks: u64,
    /// The index over its keys, once there are enough of them and one has needed it.
    index: Option<Index>,
}

impl<'a> Names<'a> {
    /// Enters an object. Fails if there's no memory for it.
    pub(super) fn open(&mut self) -> Result<(), NoMemory> {
        let object = Object {
            first: self.keys.len(),
            marks: 0,
            index: None,
        };
        memory::push(&mut self.objects, object)
    }

    /// Leaves the innermost object, and forgets its keys.
    pub(super) fn close(&mut self) {
        if let Some(object) = self.objects.pop() {
            self.keys.truncate(object.first);
        }
    }

    /// Adds the key at `start` to the innermost object, and returns it. Fails if the object has it already, or if
    /// there's no memory.
    pub(super) fn add(&mut self, key: Cow<'a, str>, start: usize) -> Result<Cow<'a, str>, Stop> {
        let no_memory = |NoMemory| Stop::Fault(Fault::new(FaultKind::NoMemory, start));
        let Some(object) = self.objects.last_mut() else {
            return Ok(key);
        };
        let known = self.keys.get(object.first..).unwrap_or_default();
        let key_of = |position: usize| known.get(position).map(|(key, _)| &**key);
        let mark = mark(key.as_bytes());
        let is_marked = object.marks & mark != 0;
        object.marks |= mark;
        if is_marked && object.index.is_none() && known.len() >= SEARCH_INDEXED_FROM {
            object.index = Some(Index::try_new(known.iter().map(|(key, _)| &**key), key_of).map_err(no_memory)?);
        }
        let earlier = match &object.index {
            _ if !is_marked => None,
            Some(index) => index.find(&key, key_of).map(|(first, _)| first),
            None => known.iter().position(|(known, _)| is_same(known, &key)),
        };
        if let Some((_, first)) = earlier.and_then(|earlier| known.get(earlier)) {
            return Err(Stop::Duplicate {
                key: memory::boxed(&key).map_err(no_memory)?,
                first: *first,
                second: start,
            });
        }
        if let Some(index) = &mut object.index {
            index.try_push(&key, key_of).map_err(no_memory)?;
        }
        let copy = match &key {
            Cow::Borrowed(key) => Cow::Borrowed(*key),
            Cow::Owned(key) => Cow::Owned(memory::copy(key, 0).map_err(no_memory)?),
        };
        memory::push(&mut self.keys, (copy, start)).map_err(no_memory)?;
        Ok(key)
    }
}

/// Returns the mark of `key`. Two keys can have the same one.
fn mark(key: &[u8]) -> u64 {
    let byte = |position: usize| u32::try_from(key.len()).unwrap_or(u32::MAX) ^ key.get(position).map_or(0, |&byte| u32::from(byte) << 8);
    let mixed = byte(0) ^ byte(key.len() / 2).rotate_left(8) ^ byte(key.len().wrapping_sub(1)).rotate_left(16);
    1 << (mixed.wrapping_mul(0x9E37_79B1) >> 26)
}
