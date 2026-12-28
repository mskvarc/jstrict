//! Reads the variant of an enum.
//!
//! A variant without content is a string with its name. Any other variant is an object with one member, where the key
//! is the name and the value is the content.

use crate::{
    error::Error,
    location::Location,
    serde::{depth::Depth, deserializer::Deserializer, plain_number::Decimals},
    value_ref::{Member, ValueRef, View},
};
use core::marker::PhantomData;
use serde_core::{
    Deserializer as SerdeDeserializer,
    de::{DeserializeSeed, EnumAccess, Error as _, Unexpected, VariantAccess, Visitor, value::BorrowedStrDeserializer},
};

/// The variant that a value represents.
pub(super) enum Variant<'a> {
    /// The string with its name, and the value that this string is.
    Name(&'a str, ValueRef<'a>),
    /// The member with its name, and its content.
    Member(Member<'a>, Deserializer<'a>),
}

impl<'a> Variant<'a> {
    /// Returns the variant that `value` at `depth` represents, or `None` if a value of that kind never represents one.
    /// An object fails if it doesn't have exactly one member. `decimals` is for the numbers in the content.
    pub(super) fn of(value: ValueRef<'a>, depth: Depth, decimals: Decimals) -> Result<Option<Variant<'a>>, Error> {
        match value.view() {
            View::String(name) => Ok(Some(Variant::Name(name, value))),
            View::Object(object) => {
                let mut members = object.members();
                match (members.next(), members.next()) {
                    (Some(member), None) => {
                        let depth = depth.deeper().map_err(Error::custom)?;
                        Ok(Some(Variant::Member(member, Deserializer::at(member.value(), depth, decimals))))
                    }
                    _ => Err(Error::invalid_value(
                        Unexpected::Map,
                        &"an object with one member, which is the variant of an enum",
                    )),
                }
            }
            View::Null | View::Bool(_) | View::Number(_) | View::Array(_) => Ok(None),
        }
    }

    /// Returns the name.
    fn name(&self) -> &'a str {
        match self {
            Variant::Name(name, _) => name,
            Variant::Member(member, _) => member.key(),
        }
    }

    /// Returns the location of the name.
    fn location(&self) -> Option<Location> {
        match self {
            Variant::Name(_, string) => string.location(),
            Variant::Member(member, _) => member.key_location(),
        }
    }

    /// Returns the deserializer for the content. If there isn't any, the error says what the type `expected`.
    fn content(self, expected: &'static str) -> Result<Deserializer<'a>, Error> {
        match self {
            Variant::Name(_, _) => Err(Error::invalid_type(Unexpected::UnitVariant, &expected)),
            Variant::Member(_, content) => Ok(content),
        }
    }
}

impl<'de> EnumAccess<'de> for Variant<'de> {
    type Error = Error;
    type Variant = Variant<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Variant<'de>), Error> {
        let name = seed.deserialize(BorrowedStrDeserializer::new(self.name()));
        Ok((name.map_err(|error: Error| error.or_at(|| self.location()))?, self))
    }
}

impl<'de> VariantAccess<'de> for Variant<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        match self {
            Variant::Name(_, _) => Ok(()),
            // The type expects no content, so the only value that can be here is null.
            Variant::Member(_, content) => content.feed(PhantomData),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        self.content("newtype variant")?.feed(seed)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        self.content("tuple variant")?.deserialize_tuple(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(self, _fields: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        self.content("struct variant")?.deserialize_map(visitor)
    }
}
