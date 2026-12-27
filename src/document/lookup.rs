//! Finds the members of an object by key.
//!
//! A small object is scanned from its first member. A large one has an [`Index`], which is built together with the
//! document, so nothing has to be written behind a shared reference. The index numbers the members from 0, and a list
//! next to it has the node of each one.

#[cfg(test)]
mod tests;

use crate::{
    document::{Document, Node, NodeRef, Table},
    index::Index,
    memory::{self, NoMemory},
    same_text::is_same,
};
use alloc::vec::Vec;

/// How many members an object of a document needs to get an index.
///
/// An index only pays off after several lookups in the same object, and most documents are read for a few of their
/// keys. So small objects don't have one. With fewer members than this a scan is short, even in a text that somebody
/// made to be slow.
pub(super) const DOCUMENT_INDEXED_FROM: u32 = 128;

/// An object that has an index.
#[derive(Clone)]
pub(crate) struct LargeObject {
    /// The node of the object.
    object: u32,
    /// The nodes of its keys.
    keys: Vec<u32>,
    /// Finds the positions in `keys` by the text of a key.
    index: Index,
}

/// A member of an object, as a lookup finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// Its position among the members, counted from 0.
    pub(crate) position: usize,
    /// The node of its key. The node of its value comes right after it.
    pub(crate) key: u32,
}

/// Returns a function from a position in `keys` to the text of that key.
fn key_in<'k>(source: &'k str, table: &'k Table, keys: &'k [u32]) -> impl Fn(usize) -> Option<&'k str> {
    move |position| Some(table.key(source, table.node(*keys.get(position)?)?))
}

impl LargeObject {
    /// Builds the indexes for the objects in `large`, and returns them in the order of their nodes. `large` lists the
    /// objects of `table` that need one. Fails if there's no memory for them.
    pub(crate) fn all(source: &str, table: &Table, large: &[u32]) -> Result<Vec<LargeObject>, NoMemory> {
        let mut objects = memory::list(large.len())?;
        for &object in large {
            objects.push(LargeObject::new(source, table, object)?);
        }
        objects.sort_unstable_by_key(|large| large.object);
        Ok(objects)
    }

    /// Builds the index of `object` in one pass over its keys.
    fn new(source: &str, table: &Table, object: u32) -> Result<LargeObject, NoMemory> {
        let count = table.children(object).ok_or(NoMemory)?;
        let mut keys = memory::list(count)?;
        let mut index = Index::with_room(count)?;
        for (number, key) in table.keys(object) {
            index.push(table.key(source, key), key_in(source, table, &keys));
            keys.push(number);
        }
        Ok(LargeObject { object, keys, index })
    }

    /// Returns the member at `position`.
    fn found(&self, position: usize) -> Option<Found> {
        let key = *self.keys.get(position)?;
        Some(Found { position, key })
    }
}

/// Lookups in the node of an object.
impl<'a> NodeRef<'a> {
    /// Returns the first member with the key `key`, without looking at the ones after it.
    pub(crate) fn first(self, key: &str) -> Option<Found> {
        if self.document().large(self.number()).is_some() {
            return self.find(key).map(|(first, _)| first);
        }
        self.members_with(0, |known| is_same(self.key(known), key)).next()
    }

    /// Returns the first and the last member with the key `key`.
    pub(crate) fn find(self, key: &str) -> Option<(Found, Found)> {
        self.find_by(key, |known| self.key(known))
    }

    /// Returns the first and the last member with the key `key`, where `text` returns the text of a key. It's separate
    /// from [`find`](NodeRef::find) so that a test can count the keys that get read.
    fn find_by<'t>(self, key: &str, text: impl Fn(Node) -> &'t str) -> Option<(Found, Found)> {
        if let Some(large) = self.document().large(self.number()) {
            let key_of = |position: usize| Some(text(self.document().table().node(*large.keys.get(position)?)?));
            let (first, last) = large.index.find(key, key_of)?;
            return Some((large.found(first)?, large.found(last)?));
        }
        let mut same = self.members_with(0, |known| is_same(text(known), key));
        let first = same.next()?;
        Some((first, same.last().unwrap_or(first)))
    }

    /// Returns the next member with the same key as the member `after`.
    pub(crate) fn following(self, after: Found) -> Option<Found> {
        if let Some(large) = self.document().large(self.number()) {
            return large.found(large.index.following(after.position)?);
        }
        let key = self.key(self.document().table().node(after.key)?);
        self.members_with(after.position + 1, |known| is_same(self.key(known), key)).next()
    }

    /// Returns the text of `key`.
    fn key(self, key: Node) -> &'a str {
        self.document().table().key(self.document().source(), key)
    }

    /// Returns the members from the position `start` on whose key passes `is_wanted`. It looks at every one of them.
    fn members_with(self, start: usize, is_wanted: impl Fn(Node) -> bool) -> impl Iterator<Item = Found> {
        let members = self.document().table().keys(self.number()).enumerate().skip(start);
        let wanted = members.filter(move |&(_, (_, known))| is_wanted(known));
        wanted.map(|(position, (key, _))| Found { position, key })
    }
}

impl Document {
    /// Returns the index of `object`, if it has one.
    fn large(&self, object: u32) -> Option<&LargeObject> {
        let position = self.large.binary_search_by_key(&object, |large| large.object).ok()?;
        self.large.get(position)
    }
}
