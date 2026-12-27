//! The hash index over the keys of a large object.
//!
//! The members of an object are numbered from 0 in their order, and the members that share a key form a ring. An
//! [`Index`] finds the ring of a key by its hash, and [`Rings`] knows which members are in it. So a lookup from either
//! end, a step from one duplicate to the next and a push all take constant time, however often a key occurs, and an
//! index over nothing but equal keys is built in linear time.
//!
//! A change only hashes the keys it's about. When a member is added or removed in the middle, one pass over the numbers
//! moves the later ones to their new positions.
//!
//! The index doesn't store any keys. A method that has to compare keys takes a function that returns the key of a
//! member by its position, so an object and a document can each keep their keys in their own way.

mod gaps;
mod rings;
#[cfg(test)]
mod tests;

pub(crate) use crate::index::gaps::remove_positions;

use crate::{index::rings::Rings, memory::NoMemory, same_text::is_same};
use core::hash::{BuildHasher, Hasher};
use foldhash::fast::RandomState;
use hashbrown::{HashTable, hash_table::Entry};

/// Finds the positions of the members of an object by their keys.
#[derive(Clone)]
pub(crate) struct Index {
    /// The seed of the hash, a different one for each index. Where it's random, it makes colliding keys hard to choose.
    /// foldhash takes it from addresses and, with the feature `std`, from the clock too. So it repeats from run to run
    /// on `wasm32-unknown-unknown`, and without `std` wherever a program has fixed addresses.
    seed: RandomState,
    /// One slot for each distinct key, found by the hash of the key.
    table: HashTable<Slot>,
    /// The members of each key.
    rings: Rings,
}

/// The entry of one key.
#[derive(Clone, Copy)]
struct Slot {
    /// The hash of the key, so that the table can grow without looking at the keys.
    hash: u32,
    /// The number of the ring of members that have the key.
    ring: u32,
}

impl Slot {
    /// Whether this is the slot of `key`, whose hash is `hash`.
    fn is_of<'k>(self, hash: u32, key: &str, rings: &Rings, key_of: impl Fn(usize) -> Option<&'k str>) -> bool {
        self.hash == hash && rings.last(self.ring).and_then(key_of).is_some_and(|known| is_same(known, key))
    }
}

/// Spreads the hash of a key over 64 bits, because the table takes the bucket from the lowest bits and a tag from the
/// highest ones.
fn spread(hash: u32) -> u64 {
    u64::from(hash) << 32 | u64::from(hash)
}

impl Index {
    /// Creates an index without members that will keep them in `rings`.
    fn over_nothing(rings: Rings) -> Index {
        Index {
            seed: RandomState::default(),
            table: HashTable::new(),
            rings,
        }
    }

    /// Creates an empty index with room for `count` members. Fails if the allocation does.
    pub(crate) fn with_room(count: usize) -> Result<Index, NoMemory> {
        let mut index = Index::over_nothing(Rings::with_room(count)?);
        index.table.try_reserve(count, |slot| spread(slot.hash))?;
        Ok(index)
    }

    /// Builds the index over `keys`, in the order of the members. `key_of` returns the same keys by their positions.
    ///
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX` keys.
    pub(crate) fn new<'k>(keys: impl ExactSizeIterator<Item = &'k str>, key_of: impl Fn(usize) -> Option<&'k str>) -> Index {
        // If there's no memory for all of them at once, each push asks again, and if that fails too, the program ends
        // as it does with a `Vec`.
        let mut index = Index::with_room(keys.len()).unwrap_or_else(|NoMemory| Index::over_nothing(Rings::default()));
        index.extend(keys, key_of);
        index
    }

    /// Builds the index over `keys`, in the order of the members. `key_of` returns the same keys by their positions.
    /// Fails if there's no memory for it.
    ///
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX` keys.
    pub(crate) fn try_new<'k>(keys: impl ExactSizeIterator<Item = &'k str>, key_of: impl Fn(usize) -> Option<&'k str>) -> Result<Index, NoMemory> {
        let mut index = Index::with_room(keys.len())?;
        index.extend(keys, key_of);
        Ok(index)
    }

    /// Adds members with these `keys` after all the others.
    fn extend<'k>(&mut self, keys: impl Iterator<Item = &'k str>, key_of: impl Fn(usize) -> Option<&'k str>) {
        for key in keys {
            self.push(key, &key_of);
        }
    }

    /// Returns the positions of the first and the last member with the key, or `None` if there isn't one.
    pub(crate) fn find<'k>(&self, key: &str, key_of: impl Fn(usize) -> Option<&'k str>) -> Option<(usize, usize)> {
        let hash = self.hash(key);
        let slot = self.table.find(spread(hash), |slot| slot.is_of(hash, key, &self.rings, &key_of))?;
        self.rings.ends(slot.ring)
    }

    /// Returns the position of the next member with the same key as the one at `after`, or `None` if that's the last
    /// one.
    pub(crate) fn following(&self, after: usize) -> Option<usize> {
        self.rings.following(after)
    }

    /// Whether the index has far more room than its members need, because most of the ones it had are gone.
    ///
    /// The table never shrinks, and there are never more rings than it has buckets. Right after it grows, it has fewer
    /// than five buckets for each member. So a large part of the members has to go before a new index is worth
    /// building, and the cost of building one is constant on average for each member that was removed.
    pub(crate) fn is_sparse(&self) -> bool {
        self.table.num_buckets() / 8 > self.rings.len()
    }

    /// Adds a member after all the others.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX` members.
    pub(crate) fn push<'k>(&mut self, key: &str, key_of: impl Fn(usize) -> Option<&'k str>) {
        let member = self.rings.push();
        self.give(key, member, key_of);
    }

    /// Adds a member after all the others. Fails if there's no memory for it.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX` members.
    pub(crate) fn try_push<'k>(&mut self, key: &str, key_of: impl Fn(usize) -> Option<&'k str>) -> Result<(), NoMemory> {
        self.rings.make_room()?;
        self.table.try_reserve(1, |slot| spread(slot.hash))?;
        self.push(key, key_of);
        Ok(())
    }

    /// Adds a member at the position `at`, and moves the member there and all later ones back.
    ///
    /// `key_of` returns the keys by their positions before the change.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX` members.
    pub(crate) fn insert<'k>(&mut self, at: u32, key: &str, key_of: impl Fn(usize) -> Option<&'k str>) {
        let position = self.rings.insert(at);
        self.give(key, at, |new| key_of(new - usize::from(new > position)));
    }

    /// Removes the members at the positions `gone`, and moves the later ones forward.
    ///
    /// The positions are in order, and they have to be those of the last few members with the key, or of all of them.
    pub(crate) fn remove(&mut self, key: &str, gone: &[usize]) {
        let hash = self.hash(key);
        if let (Some(&start), Some(&end)) = (gone.first(), gone.last())
            && let Ok(slot) = self.table.find_entry(spread(hash), |slot| self.rings.last(slot.ring) == Some(end))
            && !self.rings.cut(slot.get().ring, start)
        {
            slot.remove();
        }
        self.rings.close_gaps(gone);
    }

    /// Changes the key of all members with the key `from` to `to`. The last of them is at `last`.
    ///
    /// `key_of` returns the keys by their positions, either before or after the change.
    pub(crate) fn rename<'k>(&mut self, last: usize, from: &str, to: &str, key_of: impl Fn(usize) -> Option<&'k str>) {
        let hash = self.hash(from);
        let Ok(slot) = self.table.find_entry(spread(hash), |slot| self.rings.last(slot.ring) == Some(last)) else {
            return;
        };
        let (Slot { ring, .. }, _) = slot.remove();
        let Some(last) = self.rings.close(ring) else {
            return;
        };
        self.give(to, last, key_of);
    }

    /// Gives `key` to the members of the ring that ends at `last`, together with any members that already have it.
    fn give<'k>(&mut self, key: &str, last: u32, key_of: impl Fn(usize) -> Option<&'k str>) {
        let hash = self.hash(key);
        let is_of_key = |slot: &Slot| slot.is_of(hash, key, &self.rings, &key_of);
        match self.table.entry(spread(hash), is_of_key, |slot| spread(slot.hash)) {
            Entry::Occupied(slot) => self.rings.join(slot.get().ring, last),
            Entry::Vacant(slot) => {
                let ring = self.rings.open(last);
                slot.insert(Slot { hash, ring });
            }
        }
    }

    /// Returns the low half of the hash of a key.
    fn hash(&self, key: &str) -> u32 {
        let mut hasher = self.seed.build_hasher();
        hasher.write(key.as_bytes());
        let [a, b, c, d, ..] = hasher.finish().to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }
}
