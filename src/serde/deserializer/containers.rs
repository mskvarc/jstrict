//! Goes through the items of an array and the members of an object, one after the other.

use crate::{
    error::Error,
    serde::{
        depth::Depth,
        deserializer::{
            Deserializer,
            key::{Key, Text},
        },
        plain_number::Decimals,
    },
    value_ref::{ArrayRef, ArrayRefIter, Member, ObjectRef, ObjectRefMembers},
};
use alloc::string::ToString;
use serde_core::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};

/// Shows the items of `array` to a visitor. `depth` is the depth of the items, and `decimals` is for their numbers.
pub(super) fn show_items<'de, V: Visitor<'de>>(array: ArrayRef<'de>, depth: Depth, decimals: Decimals, visitor: V) -> Result<V::Value, Error> {
    let mut items = Items {
        rest: array.iter(),
        depth,
        decimals,
    };
    let read = visitor.visit_seq(&mut items)?;
    let left = items.rest.len();
    match items.rest.next() {
        None => Ok(read),
        Some(extra) => Err(too_many(array.len(), left).or_at(|| extra.location())),
    }
}

/// Shows the members of `object` to a visitor. `depth` is the depth of their values, and `decimals` is for the numbers
/// among them.
pub(super) fn show_members<'de, V: Visitor<'de>>(object: ObjectRef<'de>, depth: Depth, decimals: Decimals, visitor: V) -> Result<V::Value, Error> {
    let mut members = Members {
        rest: object.members(),
        open: None,
        depth,
        decimals,
    };
    let read = visitor.visit_map(&mut members).map_err(|error| match members.open {
        // The type has seen the key and failed before it read the value, as it does for a field that it already has.
        Some(member) => error.or_at(|| member.key_location()),
        None => error,
    })?;
    let left = members.rest.len();
    match members.rest.next() {
        None => Ok(read),
        Some(extra) => Err(too_many(object.len(), left).or_at(|| extra.key_location())),
    }
}

/// Returns the error for a type that stopped with `left` of `len` items or members unread, which would lose them.
fn too_many(len: usize, left: usize) -> Error {
    let taken = (len - left).to_string();
    Error::invalid_length(len, &taken.as_str())
}

/// The items of an array that a visitor hasn't read yet.
struct Items<'a> {
    /// The items.
    rest: ArrayRefIter<'a>,
    /// The depth of the items.
    depth: Depth,
    /// What becomes of a number that no Rust number stands for.
    decimals: Decimals,
}

impl<'de> SeqAccess<'de> for Items<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        self.rest
            .next()
            .map(|item| Deserializer::at(item, self.depth, self.decimals).feed(seed))
            .transpose()
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len())
    }
}

/// The members of an object that a visitor hasn't read yet.
struct Members<'a> {
    /// The members whose keys it hasn't seen.
    rest: ObjectRefMembers<'a>,
    /// The member whose key it has seen and whose value it hasn't.
    open: Option<Member<'a>>,
    /// The depth of the values.
    depth: Depth,
    /// What becomes of a number that no Rust number stands for.
    decimals: Decimals,
}

impl<'de> MapAccess<'de> for Members<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        self.open = self.rest.next();
        let Some(member) = self.open else { return Ok(None) };
        let key = seed.deserialize(Key::new(Text::Plain(member.key()), self.depth));
        key.map(Some).map_err(|error| error.or_at(|| member.key_location()))
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let member = self.open.take().ok_or_else(|| Error::custom("a value of an object is read before its key"))?;
        Deserializer::at(member.value(), self.depth, self.decimals).feed(seed)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len())
    }
}
