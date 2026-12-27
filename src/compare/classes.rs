//! Compares values by sorting them into classes of equal ones.
//!
//! Two members with the same key can each be equal to either of two others, and trying every pairing at every level
//! takes exponential time. So every value gets a class here, starting with the innermost ones, and two values are equal
//! if they're in the same class. By the time a container gets its turn, an array is a list of classes and an object is
//! a bag of them.
//!
//! [`Contents`] lists both values and everything in them, each container before what's in it. So a walk from the end of
//! the list to its start sees the contents of a container before the container. Each value is looked up once in a hash
//! table. The hash of an object doesn't depend on the order of its members, and two objects are compared by counting
//! how often each class occurs in them. All of this takes linear time.

use crate::value_ref::{ValueRef, View};
use alloc::{vec, vec::Vec};
use core::{
    hash::{BuildHasher, Hash, Hasher},
    ops::Range,
};
use foldhash::quality::RandomState;
use hashbrown::{HashTable, hash_table::Entry};

/// Whether two values are equal.
pub(super) fn are_equal(left: ValueRef<'_>, right: ValueRef<'_>) -> bool {
    let classes = Contents::of([left, right]).classes();
    matches!(classes.as_slice(), [left, right, ..] if left == right)
}

/// A value, with its key if it's in an object. Two of these can only be equal if their keys are.
struct Keyed<'a> {
    /// The key, or `None` outside of an object.
    key: Option<&'a str>,
    /// The value.
    value: ValueRef<'a>,
    /// The positions of its direct children in the list.
    inside: Range<usize>,
}

/// Two values and everything in them. The direct children of a container are next to each other, after the container.
struct Contents<'a> {
    /// The two values, then all the others.
    list: Vec<Keyed<'a>>,
}

/// A class of equal values, as the hash table stores it.
struct Class {
    /// The hash that every value of the class has.
    hash: u64,
    /// The position of the value of this class that was seen first. It's also the number of the class.
    first: usize,
}

impl<'a> Contents<'a> {
    /// Lists both values and everything in them.
    fn of(values: [ValueRef<'a>; 2]) -> Contents<'a> {
        let keyed = |(key, value)| Keyed { key, value, inside: 0..0 };
        let mut list: Vec<_> = values.map(|value| keyed((None, value))).into();
        let mut position = 0;
        while let Some(value) = list.get(position).map(|known| known.value) {
            let start = list.len();
            match value.view() {
                View::Null | View::Bool(_) | View::Number(_) | View::String(_) => {}
                View::Array(array) => list.extend(array.iter().map(|item| keyed((None, item)))),
                View::Object(object) => list.extend(object.iter().map(|(key, value)| keyed((Some(key), value)))),
            }
            let end = list.len();
            if let Some(container) = list.get_mut(position) {
                container.inside = start..end;
            }
            position += 1;
        }
        Contents { list }
    }

    /// Returns the class of each value, by its position.
    fn classes(&self) -> Vec<usize> {
        let seed = RandomState::default();
        let mut table: HashTable<Class> = HashTable::new();
        let mut classes = vec![0; self.list.len()];
        let mut counts = vec![0; self.list.len()];
        for (position, keyed) in self.list.iter().enumerate().rev() {
            let hash = keyed.hash(&seed, &classes);
            let is_equal = |class: &Class| class.hash == hash && self.list.get(class.first).is_some_and(|first| keyed.is_equal(first, &classes, &mut counts));
            let class = match table.entry(hash, is_equal, |class| class.hash) {
                Entry::Occupied(class) => class.get().first,
                Entry::Vacant(class) => class.insert(Class { hash, first: position }).get().first,
            };
            if let Some(known) = classes.get_mut(position) {
                *known = class;
            }
        }
        classes
    }
}

impl Keyed<'_> {
    /// Returns the hash of the key and the value. `classes` has the class of each value inside.
    fn hash(&self, seed: &RandomState, classes: &[usize]) -> u64 {
        let mut state = seed.build_hasher();
        self.key.hash(&mut state);
        self.value.kind().hash(&mut state);
        let inside = classes.get(self.inside.clone()).unwrap_or_default();
        match self.value.view() {
            View::Null => {}
            View::Bool(bool) => bool.hash(&mut state),
            View::Number(number) => number.hash(&mut state),
            View::String(string) => string.hash(&mut state),
            View::Array(_) => inside.hash(&mut state),
            // A sum is the same in every order, and it changes if one class occurs once more.
            View::Object(_) => {
                let members = inside.iter().map(|class| seed.hash_one(class));
                state.write_u64(members.fold(0, u64::wrapping_add));
            }
        }
        state.finish()
    }

    /// Whether both keys and both values are equal. `classes` has the class of each value inside them, and `counts` has
    /// a zero for each class, before and after the call.
    fn is_equal(&self, other: &Keyed<'_>, classes: &[usize], counts: &mut [usize]) -> bool {
        let inside = |keyed: &Keyed<'_>| classes.get(keyed.inside.clone()).unwrap_or_default();
        self.key == other.key
            && match self.value.view() {
                View::Null => other.value.is_null(),
                View::Bool(bool) => other.value.as_bool() == Some(bool),
                View::Number(number) => other.value.as_number() == Some(number),
                View::String(string) => other.value.as_str() == Some(string),
                View::Array(_) => other.value.as_array().is_some() && inside(self) == inside(other),
                View::Object(_) => other.value.as_object().is_some() && is_same_bag(inside(self), inside(other), counts),
            }
    }
}

/// Whether each class occurs in `left` as often as in `right`. `counts` has a zero for each class, before and after the
/// call.
fn is_same_bag(left: &[usize], right: &[usize], counts: &mut [usize]) -> bool {
    for class in left {
        if let Some(count) = counts.get_mut(*class) {
            *count += 1;
        }
    }
    // Each class of `right` has to take one away. If there are as many of them as in `left`, nothing is left over.
    let has_each = right.iter().all(|class| match counts.get_mut(*class) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        Some(_) | None => false,
    });
    for class in left {
        if let Some(count) = counts.get_mut(*class) {
            *count = 0;
        }
    }
    has_each && left.len() == right.len()
}

#[cfg(test)]
mod tests {
    use crate::compare::classes::is_same_bag;

    /// The hashes of such bags differ too. So in a comparison of whole values a mistake here would only show if two of
    /// those hashes happened to be the same.
    #[test]
    fn two_bags_are_the_same_when_each_class_is_as_often_in_both() {
        let mut counts = [0; 4];
        for (left, right, expected) in [
            (&[1, 2, 1][..], &[1, 1, 2][..], true),
            (&[], &[], true),
            (&[1, 1, 2], &[1, 2, 2], false),
            (&[1, 1], &[1], false),
            (&[1], &[1, 1], false),
            (&[1, 2], &[1, 3], false),
        ] {
            assert_eq!(is_same_bag(left, right, &mut counts), expected, "{left:?} and {right:?}");
            assert_eq!(counts, [0; 4]);
        }
    }
}
