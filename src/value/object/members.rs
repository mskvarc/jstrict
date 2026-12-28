//! The storage of an object.

mod find;
#[cfg(test)]
mod tests;

pub(crate) use crate::value::object::members::find::Matches;

use crate::{
    block::Block,
    index::{Index, IndexSlot, remove_positions},
    memory::{self, NoMemory},
    value::{
        Str,
        Value,
        list::{Lent, List, Parts},
        object::{
            member::{Count, Member},
            members::find::key_in,
        },
    },
};
use alloc::{boxed::Box, vec::Vec};
use core::{
    mem,
    ptr::{self, NonNull},
    slice,
};

/// How many members an object needs to get an index.
///
/// From about this many members on, reading every key once is less work with an index than with a scan for each key,
/// even counting the work to build the index. With fewer members the scans win, and most objects are read less often
/// than that anyway.
pub(crate) const OBJECT_INDEXED_FROM: usize = 48;

/// The members of an object in order, with a place for an index over their keys from [`OBJECT_INDEXED_FROM`] members
/// on.
#[repr(C)]
pub(super) struct Members {
    /// The members.
    list: List<Member, Count>,
    /// The place for the index, or null if there are too few members for one. It lies in the block of a list that lies
    /// in a block, and otherwise in a `Box`.
    slot: *mut IndexSlot,
}

#[expect(unsafe_code, reason = "the place for the index is behind a pointer")]
// SAFETY: the place belongs to the members, or to the block that they lie in, and an index gets into it atomically.
unsafe impl Send for Members {}

#[expect(unsafe_code, reason = "the place for the index is behind a pointer")]
// SAFETY: as for `Send`.
unsafe impl Sync for Members {}

impl Default for Members {
    fn default() -> Members {
        Members::new()
    }
}

impl Members {
    /// Creates an empty list of members.
    pub(super) const fn new() -> Members {
        Members {
            list: List::new(),
            slot: ptr::null_mut(),
        }
    }

    /// Takes over the members of `list`, which may have duplicate keys.
    ///
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX`.
    pub(super) fn from_list(list: Vec<Member>) -> Members {
        let mut members = Members {
            list: List::from_vec(list),
            slot: ptr::null_mut(),
        };
        members.slot_when_large();
        members
    }

    /// Returns members that lie in a block.
    ///
    /// # Safety
    ///
    /// As for [`List::frozen`], and `slot` is one in the same block that the block drops, or null if there are fewer than
    /// [`OBJECT_INDEXED_FROM`] members.
    #[expect(unsafe_code, reason = "a block is filled before there's a list of it")]
    #[inline]
    pub(super) unsafe fn frozen(items: NonNull<Member>, count: usize, block: Block, slot: *mut IndexSlot) -> Members {
        // SAFETY: as the caller promises.
        let list = unsafe { List::frozen(items, count, block) };
        Members { list, slot }
    }

    /// Moves the members out of their block. The place for an index becomes one of its own too.
    ///
    /// # Safety
    ///
    /// As for [`List::leave_block`].
    #[expect(unsafe_code, reason = "the members don't become owners by this")]
    pub(super) unsafe fn leave_block(&mut self) -> Result<(), NoMemory> {
        // SAFETY: as the caller promises.
        unsafe { self.list.leave_block() }?;
        // The place that belonged to the block stays there.
        self.slot = ptr::null_mut();
        self.slot_when_large();
        Ok(())
    }

    /// Returns the list of the members.
    #[inline]
    pub(super) fn list(&self) -> &List<Member, Count> {
        &self.list
    }

    /// Returns a list of its own with a copy of the members, or `None` if one of the values has parts.
    pub(super) fn copy_of_flat_members(&self) -> Option<Members> {
        let mut copy = Members {
            list: self.list.copy_of_flat_parts()?,
            slot: ptr::null_mut(),
        };
        copy.slot_when_large();
        Some(copy)
    }

    /// Returns a second object with the same members, if the list is frozen.
    pub(super) fn share(&self) -> Option<Members> {
        Some(Members {
            list: self.list.share()?,
            slot: self.slot,
        })
    }

    /// Returns the members.
    #[inline]
    pub(super) fn as_slice(&self) -> &[Member] {
        self.list.as_slice()
    }

    /// Returns the members for changes. The caller may change the values but not the keys.
    #[inline]
    pub(super) fn as_mut_slice(&mut self) -> &mut [Member] {
        if self.list.is_frozen() {
            self.list.as_mut_slice();
            if self.list.is_heap() {
                // The place that belonged to the block stays there.
                self.slot = ptr::null_mut();
                self.slot_when_large();
            }
        }
        self.list.as_mut_slice()
    }

    /// Lends the members as a `Vec`. The index and its place stay what they are, and the caller puts them right.
    fn vec(&mut self) -> Lent<'_, Member, Count> {
        if !self.list.is_heap() {
            self.slot = ptr::null_mut();
            // The callers add members, so this makes space for more.
            drop(self.list.lend_to_grow());
            self.slot_when_large();
        }
        self.list.lend()
    }

    /// Moves the members out.
    pub(super) fn into_parts(mut self) -> Parts<Member, Count> {
        self.drop_slot();
        Parts::new(mem::replace(&mut self.list, List::new()))
    }

    /// Returns the index for changes and the members, if the index has been built. The list has to be in a `Vec`.
    #[expect(unsafe_code, reason = "the place for the index is behind a pointer")]
    fn index_mut(&mut self) -> Option<(&mut Index, &[Member])> {
        if !self.list.is_heap() {
            return None;
        }
        // SAFETY: the pointer is null or comes from a `Box` that belongs to this object alone.
        let slot = unsafe { self.slot.as_mut() }?;
        Some((slot.get_mut()?, self.list.as_slice()))
    }

    /// Drops the index and its place. If they lie in a block, they stay there until the block goes.
    #[expect(unsafe_code, reason = "the place for the index is behind a pointer")]
    fn drop_slot(&mut self) {
        let slot = mem::replace(&mut self.slot, ptr::null_mut());
        if !slot.is_null() && self.list.is_heap() {
            // SAFETY: with the list in a `Vec`, it comes from the `Box` in `slot_when_large`, which is one of an array of one, and
            // that has the same layout. Nothing refers to it any more.
            drop(unsafe { Box::from_raw(slot) });
        }
    }

    /// Makes a place for an index if there isn't one yet and there are enough members for it. Without memory for one, the
    /// lookups scan. The list has to be in a `Vec`.
    fn slot_when_large(&mut self) {
        if self.slot.is_null() && self.list.len() >= OBJECT_INDEXED_FROM {
            let slot = memory::one(IndexSlot::new(ptr::null_mut()));
            self.slot = slot.map_or(ptr::null_mut(), |slot| Box::into_raw(slot).cast());
        }
    }

    /// Appends a member.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX`.
    pub(super) fn push(&mut self, key: Str, value: Value) {
        assert!(self.list.len() < u32::MAX as usize, "an object holds at most {max} members", max = u32::MAX);
        self.vec();
        if let Some((index, list)) = self.index_mut() {
            index.push(&key, key_in(list));
        }
        self.list.lend().push(Member { key, value });
        self.slot_when_large();
    }

    /// Inserts a member at the position `at` and moves the later ones back.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX`, or if `at` is past the end.
    pub(super) fn insert_at(&mut self, at: usize, key: Str, value: Value) {
        let len = self.list.len();
        if at == len {
            return self.push(key, value);
        }
        assert!(len < u32::MAX as usize, "an object holds at most {max} members", max = u32::MAX);
        self.vec();
        // There's no member at a position past the end, so the index stays as it is and the list panics.
        let member = u32::try_from(at).ok().filter(|_| at < len);
        if let (Some((index, list)), Some(member)) = (self.index_mut(), member) {
            index.insert(member, &key, key_in(list));
        }
        self.list.lend().insert(at, Member { key, value });
        self.slot_when_large();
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
        let known = &mut self.as_mut_slice().get_mut(first)?.value;
        let known = mem::replace(known, value);
        last.or_else(|| Some(known.settle()))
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
        // Without an index, the members can stay in their block.
        if let ([only], true) = (gone, self.slot.is_null()) {
            return self.list.remove(*only).map(|member| member.value.settle());
        }
        self.vec();
        if self.list.len() - gone.len() < OBJECT_INDEXED_FROM {
            self.drop_slot();
        }
        if let Some((index, _)) = self.index_mut() {
            index.remove(key, gone);
        }
        let mut members = self.list.lend();
        let last = gone
            .last()
            .and_then(|&last| members.get_mut(last))
            .map(|member| mem::take(&mut member.value).settle());
        remove_positions(&mut members, gone);
        drop(members);
        if self.index_mut().is_some_and(|(index, _)| index.is_sparse()) {
            self.forget_index();
        }
        last
    }

    /// Changes the key of every member with the key `from` to `to`, and returns how many there were.
    pub(super) fn rename(&mut self, from: &str, to: &Str) -> usize {
        let positions: Vec<usize> = self.positions_from(self.first(from)).collect();
        if from != to.as_str() && !positions.is_empty() {
            if !self.slot.is_null() {
                self.vec();
            }
            let list = self.list.as_mut_slice();
            for &position in &positions {
                if let Some(member) = list.get_mut(position) {
                    member.key = to.clone();
                }
            }
            if let (Some((index, list)), Some(&last)) = (self.index_mut(), positions.last()) {
                index.rename(last, from, to, key_in(list));
            }
        }
        positions.len()
    }

    /// Keeps only the members for which `keep` returns `true`.
    pub(super) fn retain(&mut self, mut keep: impl FnMut(&str, &mut Value) -> bool) {
        let len = self.list.len();
        self.vec();
        let changed = Retained { members: self, len };
        changed.members.list.lend().retain_mut(|member| keep(&member.key, &mut member.value));
    }

    /// Sorts the members by the code points of their keys. Duplicates stay in their order.
    pub(super) fn sort(&mut self) {
        self.as_mut_slice().sort_by(|left, right| left.key.cmp(&right.key));
        self.forget_index();
    }

    /// Removes all members and keeps the capacity.
    pub(super) fn clear(&mut self) {
        self.vec();
        self.drop_slot();
        self.list.lend().clear();
    }

    /// Drops the last member of an object that nobody reads any more, so the index can stay as it is.
    pub(super) fn drop_last(&mut self) {
        // The list is never frozen here, because a frozen one has nothing to drop. If it were, this takes its place for an index
        // away before the last member goes, and then the block keeps what belongs to it.
        self.as_mut_slice();
        self.list.pop();
    }

    /// Drops the index, so that a later lookup builds a new one. The list isn't frozen.
    #[expect(unsafe_code, reason = "the place for the index is behind a pointer")]
    fn forget_index(&mut self) {
        // SAFETY: the pointer is null, or the place is that of this object alone. That's so in a block too, because another
        // value could only refer to it if the list were frozen.
        if let Some(slot) = unsafe { self.slot.as_mut() } {
            slot.clear();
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
            // The number of members has changed, and with it whether there's a place for an index.
            self.members.vec();
            self.members.drop_slot();
            self.members.slot_when_large();
        }
    }
}

impl Drop for Members {
    #[inline]
    fn drop(&mut self) {
        if !self.slot.is_null() {
            self.drop_slot();
        }
    }
}
