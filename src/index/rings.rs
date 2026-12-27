//! Keeps the members of an object, by number, in rings of members that share a key.
//!
//! `next` links each member of a ring to the next one, and the last one back to the first. The last member represents
//! its ring: it links to the first one, and it's where a new member is added. A member that was just added is a ring of
//! its own. Swapping two links joins two rings, or splits one in two.
//!
//! Both lists hold plain numbers, and nothing here knows about keys or hashes. So when a member is added or removed,
//! the pass that renumbers the later ones costs less than moving the members themselves.

#[cfg(test)]
mod tests;

use crate::{
    index::gaps::remove_positions,
    memory::{self, NoMemory},
};
use alloc::vec::Vec;
use core::iter;

/// The most gaps that are closed one at a time. With more than that, a single pass closes all of them, which costs more
/// than the pass for one gap.
const FEW: usize = 4;

/// The rings of members of an object.
#[derive(Clone, Default)]
pub(super) struct Rings {
    /// For each member the next one in its ring, and for the last one in a ring the first.
    next: Vec<u32>,
    /// The last member of each ring. For a closed ring the number means nothing.
    lasts: Vec<u32>,
    /// The closed rings, whose numbers are used again for the next ones.
    closed: Vec<u32>,
}

/// Returns the number for the next member or ring if there are already `len`.
///
/// # Panics
///
/// Panics if there are already `u32::MAX`, so that every one of them has a number. A length that doesn't fit a `u32`
/// counts as `u32::MAX`.
fn number(len: usize) -> u32 {
    let number = u32::try_from(len).unwrap_or(u32::MAX);
    assert!(number < u32::MAX, "an object holds at most {max} members", max = u32::MAX);
    number
}

/// Returns the position in a list for the number of a member or a ring.
///
/// A number counts what's in a `Vec`, whose length is a `usize`, so the cast keeps its value on every target.
fn position(number: u32) -> usize {
    number as usize
}

/// Returns the members of the ring of `next` that ends at `last`, starting at the first one.
fn members(next: &[u32], last: u32) -> impl Iterator<Item = u32> {
    let after = |number: u32| next.get(position(number)).copied();
    iter::successors(after(last), move |&number| after(number).filter(|&next| next > number))
}

/// Joins two rings of `next` into one that is in order, and returns its last member. Each ring is given by its last
/// member.
///
/// It walks one ring while the other one waits. The link of the waiting ring's last member says where that ring
/// continues. So wherever the joined order crosses from one ring to the other, swapping two links is enough.
fn join(next: &mut [u32], left: u32, right: u32) -> u32 {
    let (walked, waiting) = if next.get(position(left)) < next.get(position(right)) {
        (left, right)
    } else {
        (right, left)
    };
    if next.get(position(waiting)) > Some(&walked) {
        next.swap(position(walked), position(waiting));
        return waiting;
    }
    let mut at = next.get(position(walked)).copied();
    while let Some(number) = at
        && let Some(other) = next.get(position(waiting)).copied().filter(|&other| other > number)
    {
        if next.get(position(number)).is_none_or(|&after| after > other || after <= number) {
            next.swap(position(number), position(waiting));
        }
        at = next.get(position(number)).copied();
    }
    left.max(right)
}

impl Rings {
    /// Creates rings without members, with room for `count` of them. Fails if the allocation does.
    pub(super) fn with_room(count: usize) -> Result<Rings, NoMemory> {
        Ok(Rings {
            next: memory::list(count)?,
            lasts: memory::list(count)?,
            closed: Vec::new(),
        })
    }

    /// Returns the number of members.
    pub(super) fn len(&self) -> usize {
        self.next.len()
    }

    /// Returns the position of the last member of the ring.
    pub(super) fn last(&self, ring: u32) -> Option<usize> {
        self.lasts.get(position(ring)).copied().map(position)
    }

    /// Returns the positions of the first and the last member of the ring.
    pub(super) fn ends(&self, ring: u32) -> Option<(usize, usize)> {
        let last = self.last(ring)?;
        Some((position(*self.next.get(last)?), last))
    }

    /// Returns the position of the member that follows the one at `after` in its ring, or `None` if that's the last
    /// one.
    pub(super) fn following(&self, after: usize) -> Option<usize> {
        let next = position(*self.next.get(after)?);
        (next > after).then_some(next)
    }

    /// Makes sure that there's space for one more member in a ring of its own. Fails if there's no memory for it.
    pub(super) fn make_room(&mut self) -> Result<(), NoMemory> {
        memory::make_room(&mut self.next)?;
        memory::make_room(&mut self.lasts)
    }

    /// Adds a member after all the others, in a ring of its own, and returns its number.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX` members.
    pub(super) fn push(&mut self) -> u32 {
        let new = number(self.next.len());
        self.next.push(new);
        new
    }

    /// Adds a member with the number `at` in a ring of its own, moves the later ones back, and returns its position.
    ///
    /// # Panics
    ///
    /// Panics if there are already `u32::MAX` members.
    pub(super) fn insert(&mut self, at: u32) -> usize {
        // This is the new number of the last member, so no member goes past it. The number of a closed ring means
        // nothing, and it's capped here as well.
        let last = number(self.next.len());
        self.change_numbers(|number| last.min(number + u32::from(number >= at)));
        self.next.insert(position(at), at);
        position(at)
    }

    /// Gives a number to the ring that ends at `last`, and returns that number.
    pub(super) fn open(&mut self, last: u32) -> u32 {
        if let Some(ring) = self.closed.pop()
            && let Some(known) = self.lasts.get_mut(position(ring))
        {
            *known = last;
            return ring;
        }
        let ring = number(self.lasts.len());
        self.lasts.push(last);
        ring
    }

    /// Takes the number away from the ring, and returns its last member.
    pub(super) fn close(&mut self, ring: u32) -> Option<u32> {
        self.closed.push(ring);
        self.lasts.get(position(ring)).copied()
    }

    /// Joins the ring that ends at `last`, and doesn't have a number, to the ring `ring`.
    pub(super) fn join(&mut self, ring: u32, last: u32) {
        if let Some(known) = self.lasts.get_mut(position(ring)) {
            *known = join(&mut self.next, *known, last);
        }
    }

    /// Splits off the members of the ring from the position `start` on, and returns whether any are left in it. If none
    /// are, the ring is closed.
    pub(super) fn cut(&mut self, ring: u32, start: usize) -> bool {
        let Some(last) = self.lasts.get_mut(position(ring)) else {
            return false;
        };
        let kept = members(&self.next, *last).take_while(|&number| position(number) < start).last();
        if let Some(kept) = kept {
            self.next.swap(position(kept), position(*last));
            *last = kept;
        } else {
            self.closed.push(ring);
        }
        kept.is_some()
    }

    /// Removes the members at the positions `gone`, and gives the later ones their new numbers. The positions are in
    /// order, and none of them may be in a ring that has a number.
    pub(super) fn close_gaps(&mut self, gone: &[usize]) {
        if gone.len() > FEW {
            return self.close_many_gaps(gone);
        }
        let left = (0..self.next.len()).rev();
        remove_positions(&mut self.next, gone);
        for (&at, left) in gone.iter().rev().zip(left) {
            // If the gap is at the end, there are no later members to renumber.
            if at < left
                && let Ok(at) = u32::try_from(at)
            {
                self.change_numbers(|number| number - u32::from(number > at));
            }
        }
    }

    /// Does the same as [`close_gaps`](Rings::close_gaps), in a number of steps that doesn't grow with the number of
    /// gaps.
    fn close_many_gaps(&mut self, gone: &[usize]) {
        let mut moved: Vec<u32> = (0..).take(self.next.len()).collect();
        let ends = gone.iter().skip(1).copied().chain([moved.len()]);
        for ((&at, end), gaps) in gone.iter().zip(ends).zip(1..) {
            for number in moved.iter_mut().take(end).skip(at + 1) {
                *number -= gaps;
            }
        }
        remove_positions(&mut self.next, gone);
        // The number of a closed ring can be past the last member.
        self.change_numbers(|number| moved.get(position(number)).copied().unwrap_or(number));
    }

    /// Applies `change` to every number of a member in both lists.
    fn change_numbers(&mut self, change: impl Fn(u32) -> u32) {
        for number in &mut self.next {
            *number = change(*number);
        }
        for number in &mut self.lasts {
            *number = change(*number);
        }
    }
}
