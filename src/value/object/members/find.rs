//! Finds the members of an object by their keys, with a scan or with the index.

use crate::{
    index::Index,
    inline_text::{InlineText, Text},
    same_text::is_same,
    value::{
        Value,
        object::{member::Member, members::Members},
    },
};
use core::iter;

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
pub(super) fn key_in<'k>(list: &'k [Member]) -> impl Fn(usize) -> Option<&'k str> {
    |position| list.get(position).map(|member| member.key.as_str())
}

/// Returns the keys of the members of `list`, in order.
fn keys(list: &[Member]) -> impl ExactSizeIterator<Item = &str> {
    list.iter().map(|member| member.key.as_str())
}

/// Returns a function that tells whether a member has the key `key`.
///
/// A short key gets the form that the members have it in, and then each comparison takes three words, whatever the length
/// of the two keys is.
#[inline]
fn has_key(key: &str) -> impl Fn(&Member) -> bool {
    let short = InlineText::short(Text::Alone(key));
    move |member| match &short {
        Some(short) => member.key.text() == short,
        None => is_same(&member.key, key),
    }
}

impl Members {
    /// Returns the index, or `None` if there is none. The third lookup of an object that is large enough builds it.
    #[expect(unsafe_code, reason = "the place for the index is behind a pointer")]
    #[inline]
    fn index(&self) -> Option<&Index> {
        // SAFETY: the pointer is null, or the place is in a `Box` that belongs to this object, or in the block of which the
        // list is an owner or a part.
        let slot = unsafe { self.slot.as_ref() }?;
        slot.get(|| Index::new(keys(self.as_slice()), key_in(self.as_slice())))
    }

    /// Returns the position of the first member with the key.
    pub(in crate::value::object) fn first(&self, key: &str) -> Option<usize> {
        match self.index() {
            Some(index) => index.find(key, key_in(self.as_slice())).map(|(first, _)| first),
            None => self.as_slice().iter().position(has_key(key)),
        }
    }

    /// Returns the position of the last member with the key.
    pub(in crate::value::object) fn last(&self, key: &str) -> Option<usize> {
        match self.index() {
            Some(index) => index.find(key, key_in(self.as_slice())).map(|(_, last)| last),
            None => self.as_slice().iter().rposition(has_key(key)),
        }
    }

    /// Returns the position of the next member with the same key as the one at `after`.
    pub(in crate::value::object) fn following(&self, after: usize) -> Option<usize> {
        if let Some(index) = self.index() {
            return index.following(after);
        }
        let list = self.as_slice();
        let key = &list.get(after)?.key;
        let later = list.get(after + 1..)?;
        later.iter().position(|known| known.key == *key).map(|position| after + 1 + position)
    }

    /// Finds out how many members have the key, and returns the value if it's only one.
    pub(in crate::value::object) fn matches(&self, key: &str) -> Matches<&Value> {
        let Some(first) = self.first(key) else {
            return Matches::None;
        };
        match self.as_slice().get(first).filter(|_| self.following(first).is_none()) {
            Some(member) => Matches::One(&member.value),
            None => Matches::Several,
        }
    }

    /// Returns the position `start`, then the positions of the later members with the same key.
    pub(super) fn positions_from(&self, start: Option<usize>) -> impl Iterator<Item = usize> {
        iter::successors(start, |&position| self.following(position))
    }
}
