//! Finds the members of an object by key.
//!
//! A small object is scanned from its first member, and so is a large one at first. Building an index takes about as
//! long as two or three scans, and many documents are read for a few of their keys or for none. So the parser only
//! notes which objects are large, and the first lookup after [`SCANS`] others builds an [`Index`] for the object. The
//! index numbers the members from 0, and a list next to it has the node of each one.
//!
//! An index that's built later can find no memory, which a parse would report and a lookup can't. Then the lookups go on
//! scanning, which is slower and gives the same answers.

#[cfg(test)]
mod tests;

use crate::{
    document::{Document, Node, NodeRef, Table, unquoted},
    index::Index,
    memory::{self, NoMemory},
    once::Once,
    same_text::{has_same_bytes, is_same},
};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

/// How many members an object of a document needs to get an index.
///
/// With fewer members than this a scan is short, even in a text that somebody made to be slow.
pub(super) const DOCUMENT_INDEXED_FROM: u32 = 128;

/// How many lookups scan a large object before one builds its index.
const SCANS: u32 = 2;

/// An object with so many members that it gets an index if somebody looks up a few of them.
pub(crate) struct LargeObject {
    /// The node of the object.
    object: u32,
    /// How many lookups have scanned it. Threads that count at the same time can lose one, which doesn't matter.
    scans: AtomicU32,
    /// The index, once a lookup has built it.
    keys: Once<Keys>,
}

/// The keys of an object with an index over them.
struct Keys {
    /// The nodes of the keys.
    nodes: Vec<u32>,
    /// Finds the positions in `nodes` by the text of a key.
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

impl Clone for LargeObject {
    /// The copy has no index yet.
    fn clone(&self) -> LargeObject {
        LargeObject::new(self.object)
    }
}

impl LargeObject {
    /// Returns the objects with the nodes `large`, in the order of their nodes. Fails if there's no memory for the list.
    pub(crate) fn all(large: &[u32]) -> Result<Vec<LargeObject>, NoMemory> {
        let mut objects = memory::list(large.len())?;
        objects.extend(large.iter().copied().map(LargeObject::new));
        objects.sort_unstable_by_key(|large| large.object);
        Ok(objects)
    }

    /// The object with the node `object`, without an index.
    fn new(object: u32) -> LargeObject {
        LargeObject {
            object,
            scans: AtomicU32::new(0),
            keys: Once::new(),
        }
    }

    /// Returns the keys with their index, or `None` if the lookup has to scan the object. The first lookup after
    /// [`SCANS`] others builds the index of the object `node`, which is this one.
    fn indexed(&self, node: NodeRef<'_>) -> Option<&Keys> {
        if let Some(keys) = self.keys.get() {
            return Some(keys);
        }
        let scans = self.scans.load(Ordering::Relaxed);
        if scans < SCANS {
            self.scans.store(scans + 1, Ordering::Relaxed);
            return None;
        }
        self.keys.get_or_make(|| Keys::of(node)).ok()
    }
}

impl Keys {
    /// Builds the index of `object` in one pass over its keys.
    #[cold]
    #[inline(never)]
    fn of(object: NodeRef<'_>) -> Result<Keys, NoMemory> {
        let table = object.document().table();
        let count = table.children(object.number()).ok_or(NoMemory)?;
        let mut nodes: Vec<u32> = memory::list(count)?;
        let mut index = Index::with_room(count)?;
        for (number, key) in table.keys(object.number()) {
            index.push(object.key(key), |position| Some(object.key(table.node(*nodes.get(position)?)?)));
            nodes.push(number);
        }
        Ok(Keys { nodes, index })
    }

    /// Returns the first and the last member with the key `key`. The keys are those of a document with the nodes `table`,
    /// and `text` returns the text of one.
    fn find<'t>(&self, key: &str, table: &Table, text: impl Fn(Node) -> &'t str) -> Option<(Found, Found)> {
        let (first, last) = self.index.find(key, |position| Some(text(table.node(*self.nodes.get(position)?)?)))?;
        Some((self.found(first)?, self.found(last)?))
    }

    /// Returns the member at `position`.
    fn found(&self, position: usize) -> Option<Found> {
        let key = *self.nodes.get(position)?;
        Some(Found { position, key })
    }
}

/// Lookups in the node of an object.
impl<'a> NodeRef<'a> {
    /// Returns the first member with the key `key`, without looking at the ones after it.
    pub(crate) fn first(self, key: &str) -> Option<Found> {
        if let Some(keys) = self.indexed() {
            let found = keys.find(key, self.document().table(), |known| self.key(known));
            return found.map(|(first, _)| first);
        }
        self.members_with(key, 0).next()
    }

    /// Returns the first and the last member with the key `key`.
    pub(crate) fn find(self, key: &str) -> Option<(Found, Found)> {
        self.find_by(key, |known| self.key(known))
    }

    /// Returns the first and the last member with the key `key`, where `text` returns the text of a key in an index. It's
    /// separate from [`find`](NodeRef::find) so that a test can count the keys that get read.
    fn find_by<'t>(self, key: &str, text: impl Fn(Node) -> &'t str) -> Option<(Found, Found)> {
        if let Some(keys) = self.indexed() {
            return keys.find(key, self.document().table(), text);
        }
        let mut same = self.members_with(key, 0);
        let first = same.next()?;
        Some((first, same.last().unwrap_or(first)))
    }

    /// Returns the next member with the same key as the member `after`.
    pub(crate) fn following(self, after: Found) -> Option<Found> {
        if let Some(keys) = self.indexed() {
            return keys.found(keys.index.following(after.position)?);
        }
        let key = self.key(self.document().table().node(after.key)?);
        self.members_with(key, after.position + 1).next()
    }

    /// Returns the keys of the object with their index, or `None` if the lookup has to scan them.
    fn indexed(self) -> Option<&'a Keys> {
        self.document().large(self.number())?.indexed(self)
    }

    /// Returns the text of `key`.
    fn key(self, key: Node) -> &'a str {
        self.document().table().key(self.document().source(), key)
    }

    /// Whether `known` has the text `key`.
    ///
    /// The node says how long a key without an escape is. So most of the other keys are ruled out without a look at the
    /// text.
    #[inline]
    fn has_text(self, known: Node, key: &str) -> bool {
        if known.has_escape() {
            return is_same(self.key(known), key);
        }
        let quoted = known.start as usize..known.end as usize;
        quoted.len() == key.len() + 2 && {
            let text = self.document().source().as_bytes().get(unquoted(quoted.start, quoted.end));
            text.is_some_and(|text| has_same_bytes(text, key.as_bytes()))
        }
    }

    /// Returns the members from the position `start` on that have the key `key`. It looks at every one of them.
    #[inline]
    fn members_with(self, key: &str, start: usize) -> impl Iterator<Item = Found> {
        let members = self.document().table().keys(self.number()).enumerate().skip(start);
        let wanted = members.filter(move |&(_, (_, known))| self.has_text(known, key));
        wanted.map(|(position, (key, _))| Found { position, key })
    }
}

impl Document {
    /// Returns what is known about `object`, if it's a large one.
    fn large(&self, object: u32) -> Option<&LargeObject> {
        let position = self.large.binary_search_by_key(&object, |large| large.object).ok()?;
        self.large.get(position)
    }
}
