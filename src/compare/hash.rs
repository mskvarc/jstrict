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

use crate::{
    compare::side::{Part, Side},
    value_ref::ValueRef,
};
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
    match Part::of_a_value(value) {
        Some(value) => hash_part(value, state),
        None => hash_part(value.part(), state),
    }
}

/// Hashes a value that has been taken apart.
fn hash_part<'a, S: Side<'a>>(value: Part<'a, S>, state: &mut impl Hasher) {
    let mut secret = None;
    let mut open: Vec<S::Items> = Vec::new();
    let mut next = value;
    loop {
        match hash_outside(next, state) {
            Inside::Nothing => {}
            Inside::Items(items) => open.push(items),
            Inside::Members(members) => {
                let secret = secret.get_or_insert_with(|| Secret::of(state));
                state.write_u64(hash_of_members::<S>(members, secret));
            }
        }
        next = loop {
            let Some(items) = open.last_mut() else { return };
            match items.next() {
                Some(item) => break item.part(),
                None => {
                    open.pop();
                }
            }
        };
    }
}

/// The parts of a value that still have to be hashed.
enum Inside<'a, S: Side<'a>> {
    /// No parts.
    Nothing,
    /// The items of an array.
    Items(S::Items),
    /// The members of an object.
    Members(S::Members),
}

/// Hashes everything about a value except its parts, and returns those.
#[inline]
fn hash_outside<'a, S: Side<'a>>(value: Part<'a, S>, state: &mut impl Hasher) -> Inside<'a, S> {
    // The numbers tell the kinds apart. Because the lengths are written too, what one value writes is never the start
    // of what another one writes.
    match value {
        Part::Null => state.write_u8(1),
        Part::Bool(false) => state.write_u8(2),
        Part::Bool(true) => state.write_u8(3),
        Part::Number(number) => {
            state.write_u8(4);
            number.hash(state);
        }
        Part::String(string) => {
            state.write_u8(5);
            string.hash(state);
        }
        Part::Array(items) => {
            state.write_u8(6);
            state.write_usize(items.len());
            return Inside::Items(items);
        }
        Part::Object(_, members) => {
            state.write_u8(7);
            state.write_usize(members.len());
            return Inside::Members(members);
        }
    }
    Inside::Nothing
}

/// An object, or a container inside one, while its hash is being computed.
struct Open<'a, 's, S: Side<'a>> {
    /// The remaining parts.
    parts: Parts<'a, S>,
    /// The hash so far of the items of an array, or of the current member of an object.
    state: FoldHasher<'s>,
    /// The sum of the hashes of the members that came before the current one.
    sum: u64,
}

/// The remaining parts of a container.
enum Parts<'a, S: Side<'a>> {
    /// The items of an array.
    Items(S::Items),
    /// The members of an object.
    Members(S::Members),
}

impl<'a, 's, S: Side<'a>> Open<'a, 's, S> {
    /// Starts on a container of which nothing has been hashed yet.
    fn new(parts: Parts<'a, S>, secret: &'s Secret) -> Open<'a, 's, S> {
        Open {
            parts,
            state: secret.hasher(),
            sum: 0,
        }
    }

    /// Returns the next item, or hashes the key of the next member and returns its value.
    #[inline]
    fn next(&mut self, secret: &'s Secret) -> Option<S> {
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
fn hash_of_members<'a, S: Side<'a>>(members: S::Members, secret: &Secret) -> u64 {
    let mut current: Open<'a, '_, S> = Open::new(Parts::Members(members), secret);
    let mut around = Vec::new();
    loop {
        let Some(value) = current.next(secret) else {
            let hash = current.finish();
            let Some(container) = around.pop() else { return hash };
            current = container;
            current.state.write_u64(hash);
            continue;
        };
        let parts = match hash_outside(value.part(), &mut current.state) {
            Inside::Nothing => continue,
            Inside::Items(items) => Parts::Items(items),
            Inside::Members(members) => Parts::Members(members),
        };
        around.push(mem::replace(&mut current, Open::new(parts, secret)));
    }
}
