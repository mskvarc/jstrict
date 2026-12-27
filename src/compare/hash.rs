//! Implements `Hash` so that it agrees with `==`.
//!
//! Equal values have to write the same bytes to the caller's hasher, and the members of an object can come in any
//! order. So each member gets a hash of its own, and the object writes the sum of them. An array that isn't inside an
//! object writes its items one after the other.
//!
//! Anyone who knows the hashes of members can choose objects with the same sum. So these hashes have a secret that
//! comes from the caller's hasher: what it returns before the object is written depends on its own seed. If that seed
//! is random, nobody can work out a flood of objects with equal hashes in advance. If it's fixed, a value has the same
//! hash in every run, as a string does.

use crate::value_ref::{ArrayRef, ArrayRefIter, ObjectRef, ObjectRefIter, ValueRef, View};
use alloc::vec::Vec;
use core::{
    hash::{BuildHasher, Hash, Hasher},
    mem,
};
use foldhash::{
    SharedSeed,
    quality::{FixedState, FoldHasher},
};

/// The secret that goes into the hashes of members.
struct Secret {
    /// The seed that each hash starts from.
    start: u64,
    /// The seeds for the steps of each hash.
    steps: SharedSeed,
}

impl Secret {
    /// Derives a secret that can't be known without the seed of `state`.
    fn of(state: &impl Hasher) -> Secret {
        // Some hashers start from 0, and the seeds of the steps would then have badly spread bits.
        let start = FixedState::default().hash_one(state.finish());
        Secret {
            start,
            steps: SharedSeed::from_u64(start),
        }
    }

    /// Returns a new hasher with this secret.
    fn hasher(&self) -> FoldHasher<'_> {
        FoldHasher::with_seed(self.start, &self.steps)
    }
}

/// Hashes a value. Equal values write the same to `state`.
pub(super) fn hash(value: ValueRef<'_>, state: &mut impl Hasher) {
    let mut secret = None;
    let mut open: Vec<ArrayRefIter<'_>> = Vec::new();
    let mut next = value;
    loop {
        match hash_outside(next, state) {
            Inside::Nothing => {}
            Inside::Items(array) => open.push(array.iter()),
            Inside::Members(object) => {
                let secret = secret.get_or_insert_with(|| Secret::of(state));
                state.write_u64(hash_of_members(object, secret));
            }
        }
        next = loop {
            let Some(items) = open.last_mut() else { return };
            match items.next() {
                Some(item) => break item,
                None => {
                    open.pop();
                }
            }
        };
    }
}

/// The parts of a value that still have to be hashed.
enum Inside<'a> {
    /// No parts.
    Nothing,
    /// The items of an array.
    Items(ArrayRef<'a>),
    /// The members of an object.
    Members(ObjectRef<'a>),
}

/// Hashes everything about a value except its parts, and returns those.
fn hash_outside<'a>(value: ValueRef<'a>, state: &mut impl Hasher) -> Inside<'a> {
    // The numbers tell the kinds apart. Because the lengths are written too, what one value writes is never the start
    // of what another one writes.
    match value.view() {
        View::Null => state.write_u8(1),
        View::Bool(false) => state.write_u8(2),
        View::Bool(true) => state.write_u8(3),
        View::Number(number) => {
            state.write_u8(4);
            number.hash(state);
        }
        View::String(string) => {
            state.write_u8(5);
            string.hash(state);
        }
        View::Array(array) => {
            state.write_u8(6);
            state.write_usize(array.len());
            return Inside::Items(array);
        }
        View::Object(object) => {
            state.write_u8(7);
            state.write_usize(object.len());
            return Inside::Members(object);
        }
    }
    Inside::Nothing
}

/// An object, or a container inside one, while its hash is being computed.
struct Open<'a, 's> {
    /// The remaining parts.
    parts: Parts<'a>,
    /// The hash so far of the items of an array, or of the current member of an object.
    state: FoldHasher<'s>,
    /// The sum of the hashes of the members that came before the current one.
    sum: u64,
}

/// The remaining parts of a container.
enum Parts<'a> {
    /// The items of an array.
    Items(ArrayRefIter<'a>),
    /// The members of an object.
    Members(ObjectRefIter<'a>),
}

impl<'a, 's> Open<'a, 's> {
    /// Starts on a container of which nothing has been hashed yet.
    fn new(parts: Parts<'a>, secret: &'s Secret) -> Open<'a, 's> {
        Open {
            parts,
            state: secret.hasher(),
            sum: 0,
        }
    }

    /// Returns the next item, or hashes the key of the next member and returns its value.
    fn next(&mut self, secret: &'s Secret) -> Option<ValueRef<'a>> {
        match &mut self.parts {
            Parts::Items(items) => items.next(),
            Parts::Members(members) => {
                let (key, value) = members.next()?;
                self.sum = self.finish();
                self.state = secret.hasher();
                key.hash(&mut self.state);
                Some(value)
            }
        }
    }

    /// Returns the hash of the parts so far. For an object, it doesn't matter in which order they came.
    fn finish(&self) -> u64 {
        self.sum.wrapping_add(self.state.finish())
    }
}

/// Returns the hash of the members of an object, which doesn't depend on their order.
fn hash_of_members(object: ObjectRef<'_>, secret: &Secret) -> u64 {
    let mut current = Open::new(Parts::Members(object.iter()), secret);
    let mut around = Vec::new();
    loop {
        let Some(value) = current.next(secret) else {
            let hash = current.finish();
            let Some(container) = around.pop() else { return hash };
            current = container;
            current.state.write_u64(hash);
            continue;
        };
        let parts = match hash_outside(value, &mut current.state) {
            Inside::Nothing => continue,
            Inside::Items(array) => Parts::Items(array.iter()),
            Inside::Members(object) => Parts::Members(object.iter()),
        };
        around.push(mem::replace(&mut current, Open::new(parts, secret)));
    }
}
