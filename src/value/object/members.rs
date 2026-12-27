//! The storage of an object.

#[cfg(test)]
mod tests;

use crate::{
    index::{Index, remove_positions},
    memory::{Block, NoMemory},
    same_text::is_same,
    value::{Str, Value, nesting},
};
use alloc::vec::Vec;
use core::{iter, mem, slice};

/// How many members an object needs to get an index.
///
/// From about this many members on, reading every key once is less work with an index than with a scan for each key,
/// even counting the work to build the index. With fewer members the scans win, and most objects are read less often
/// than that anyway.
const OBJECT_INDEXED_FROM: usize = 48;

/// The members of an object in order, with an index over their keys from [`OBJECT_INDEXED_FROM`] members on.
#[derive(Default)]
pub(super) struct Members {
    /// The members.
    list: Vec<(Str, Value)>,
    /// The index over `list`, or `None` if there are too few members for one.
    index: Option<Block<Index>>,
}

/// How many members of an object have a key.
pub(crate) enum Matches<V> {
    /// None.
    None,
    /// One, with this value.
    One(V),
    /// More than one.
    Several,
}

/// Returns a function from the position of a member to its key.
fn key_in<'k>(list: &'k [(Str, Value)]) -> impl Fn(usize) -> Option<&'k str> {
    |position| list.get(position).map(|(key, _)| key.as_str())
}

/// Returns the keys of the members of `list`, in order.
fn keys(list: &[(Str, Value)]) -> impl ExactSizeIterator<Item = &str> {
    list.iter().map(|(key, _)| key.as_str())
}

/// Builds the index over the members of `list`. Fails if there's no memory for it. Kept out of line because few objects
/// are that large.
#[inline(never)]
fn try_index(list: &[(Str, Value)]) -> Result<Block<Index>, NoMemory> {
    Block::try_new(Index::try_new(keys(list), key_in(list))?)
}

impl Members {
    /// Creates an empty list of members.
    pub(super) const fn new() -> Members {
        Members { list: Vec::new(), index: None }
    }

    /// Takes over the members of `list`, which may have duplicate keys.
    ///
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX`.
    pub(super) fn from_list(list: Vec<(Str, Value)>) -> Members {
        let mut members = Members { list, index: None };
        members.build_index();
        members
    }

    /// Takes over the members of `list`, which may have duplicate keys. Fails if there's no memory for their index.
    ///
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX`.
    #[inline]
    pub(super) fn try_from_list(list: Vec<(Str, Value)>) -> Result<Members, NoMemory> {
        let index = if list.len() < OBJECT_INDEXED_FROM { None } else { Some(try_index(&list)?) };
        Ok(Members { list, index })
    }

    /// Returns the members.
    pub(super) fn as_slice(&self) -> &[(Str, Value)] {
        &self.list
    }

    /// Returns the members for changes. The caller may change the values but not the keys.
    pub(super) fn as_mut_slice(&mut self) -> &mut [(Str, Value)] {
        &mut self.list
    }

    /// Returns the members as a `Vec`.
    pub(super) fn into_list(mut self) -> Vec<(Str, Value)> {
        mem::take(&mut self.list)
    }

    /// Returns the position of the first member with the key.
    pub(super) fn first(&self, key: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.find(key, key_in(&self.list)).map(|(first, _)| first),
            None => self.list.iter().position(|(known, _)| is_same(known, key)),
        }
    }

    /// Returns the position of the last member with the key.
    pub(super) fn last(&self, key: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.find(key, key_in(&self.list)).map(|(_, last)| last),
            None => self.list.iter().rposition(|(known, _)| is_same(known, key)),
        }
    }

    /// Returns the position of the next member with the same key as the one at `after`.
    pub(super) fn following(&self, after: usize) -> Option<usize> {
        if let Some(index) = &self.index {
            return index.following(after);
        }
        let (key, _) = self.list.get(after)?;
        let mut later = self.list.iter().enumerate().skip(after + 1);
        later.find(|(_, (known, _))| is_same(known, key)).map(|(position, _)| position)
    }

    /// Finds out how many members have the key, and returns the value if it's only one.
    pub(super) fn matches(&self, key: &str) -> Matches<&Value> {
        let Some(first) = self.first(key) else {
            return Matches::None;
        };
        match self.list.get(first).filter(|_| self.following(first).is_none()) {
            Some((_, value)) => Matches::One(value),
            None => Matches::Several,
        }
    }

    /// Returns the position `start`, then the positions of the later members with the same key.
    fn positions_from(&self, start: Option<usize>) -> impl Iterator<Item = usize> {
        iter::successors(start, |&position| self.following(position))
    }

    /// Appends a member.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX`.
    pub(super) fn push(&mut self, key: Str, value: Value) {
        if let Some(index) = &mut self.index {
            index.push(&key, key_in(&self.list));
        }
        self.list.push((key, value));
        self.index_when_large();
    }

    /// Inserts a member at the position `at` and moves the later ones back.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX`, or if `at` is past the end.
    pub(super) fn insert_at(&mut self, at: usize, key: Str, value: Value) {
        if at == self.list.len() {
            return self.push(key, value);
        }
        // There's no member at a position past the end, so the index stays as it is and the list panics.
        let member = u32::try_from(at).ok().filter(|_| at < self.list.len());
        if let (Some(index), Some(member)) = (&mut self.index, member) {
            index.insert(member, &key, key_in(&self.list));
        }
        self.list.insert(at, (key, value));
        self.index_when_large();
    }

    /// Sets the value of the first member with the key and removes the others, or appends a member if there isn't one.
    /// Returns the last value that the key had.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX` members and none of them has the key.
    pub(super) fn set(&mut self, key: Str, value: Value) -> Option<Value> {
        let Some(first) = self.first(&key) else {
            self.push(key, value);
            return None;
        };
        let last = self.following(first).and_then(|second| self.remove_from(second, &key));
        let (_, known) = self.list.get_mut(first)?;
        let known = mem::replace(known, value);
        last.or(Some(known))
    }

    /// Removes every member with the key, and returns the value of the last one.
    pub(super) fn remove(&mut self, key: &str) -> Option<Value> {
        self.remove_from(self.first(key)?, key)
    }

    /// Removes the member at `start` and the later ones with the same key, and returns the value of the last one. `key`
    /// is the key of the member at `start`.
    fn remove_from(&mut self, start: usize, key: &str) -> Option<Value> {
        let several: Vec<usize>;
        let gone = if self.following(start).is_none() {
            slice::from_ref(&start)
        } else {
            several = self.positions_from(Some(start)).collect();
            &several
        };
        let last = gone.last().and_then(|&last| self.list.get_mut(last)).map(|(_, value)| value.take());
        if self.list.len() - gone.len() < OBJECT_INDEXED_FROM {
            self.index = None;
        }
        if let Some(index) = &mut self.index {
            index.remove(key, gone);
        }
        remove_positions(&mut self.list, gone);
        if self.index.as_ref().is_some_and(|index| index.is_sparse()) {
            self.build_index();
        }
        last
    }

    /// Changes the key of every member with the key `from` to `to`, and returns how many there were.
    pub(super) fn rename(&mut self, from: &str, to: &Str) -> usize {
        let positions: Vec<usize> = self.positions_from(self.first(from)).collect();
        if from != to.as_str() {
            for &position in &positions {
                if let Some((key, _)) = self.list.get_mut(position) {
                    *key = to.clone();
                }
            }
            if let (Some(index), Some(&last)) = (&mut self.index, positions.last()) {
                index.rename(last, from, to, key_in(&self.list));
            }
        }
        positions.len()
    }

    /// Keeps only the members for which `keep` returns `true`.
    pub(super) fn retain(&mut self, mut keep: impl FnMut(&str, &mut Value) -> bool) {
        let len = self.list.len();
        let changed = Retained { members: self, len };
        changed.members.list.retain_mut(|(key, value)| keep(key, value));
    }

    /// Sorts the members by the code points of their keys. Duplicates stay in their order.
    pub(super) fn sort(&mut self) {
        self.list.sort_by(|(left, _), (right, _)| left.cmp(right));
        self.build_index();
    }

    /// Removes all members and keeps the capacity.
    pub(super) fn clear(&mut self) {
        self.index = None;
        self.list.clear();
    }

    /// Drops the last member of an object that nobody reads any more, and its index too.
    pub(super) fn drop_last(&mut self) {
        self.index = None;
        self.list.pop();
    }

    /// Copies the members, but leaves each deep container empty.
    pub(super) fn outline(&self) -> Members {
        Members {
            list: self.list.iter().map(|(key, value)| (key.clone(), nesting::outline(value))).collect(),
            index: self.index.clone(),
        }
    }

    /// Drops the index, and builds a new one if there are enough members for it.
    fn build_index(&mut self) {
        self.index = None;
        self.index_when_large();
    }

    /// Builds the index if there isn't one yet and there are enough members for it.
    fn index_when_large(&mut self) {
        if self.index.is_none() && self.list.len() >= OBJECT_INDEXED_FROM {
            self.index = Some(Block::new(Index::new(keys(&self.list), key_in(&self.list))));
        }
    }
}

/// The members while a function of the caller goes through them and may remove some.
///
/// If any were removed, the index is built again when this is dropped, even if that function panics.
struct Retained<'m> {
    /// The members.
    members: &'m mut Members,
    /// How many there were at the start.
    len: usize,
}

impl Drop for Retained<'_> {
    fn drop(&mut self) {
        if self.members.list.len() != self.len {
            self.members.build_index();
        }
    }
}

impl Clone for Members {
    fn clone(&self) -> Members {
        let mut copy = self.outline();
        nesting::fill(self.list.iter().map(|(_, value)| value), copy.list.iter_mut().map(|(_, value)| value));
        copy
    }
}

impl Drop for Members {
    fn drop(&mut self) {
        nesting::release(self.list.iter_mut().map(|(_, value)| value));
    }
}
