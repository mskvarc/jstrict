//! Reads the variant of an enum straight from a text.
//!
//! A variant without content is a string with its name. Any other variant is an object with one member, where the key
//! is the name and the value is the content.

use crate::{
    error::Error,
    parse::Next,
    serde::{
        depth::Depth,
        from_text::{Part, Reading},
    },
};
use core::marker::PhantomData;
use serde_core::{
    Deserializer,
    de::{
        DeserializeSeed,
        EnumAccess,
        VariantAccess,
        Visitor,
        value::{BorrowedStrDeserializer, StrDeserializer},
    },
};

/// The variant that starts at the reader.
struct Variant<'r, 'a> {
    /// The text.
    reading: &'r mut Reading<'a>,
    /// The content, or `None` for a variant that is only its name.
    content: Option<Content<'r>>,
}

/// The content of a variant.
struct Content<'r> {
    /// The depth of its value.
    depth: Depth,
    /// Whether the type has read it.
    is_read: &'r mut bool,
}

/// Shows the variant whose name is the string that starts here.
#[inline]
pub(super) fn show_name<'a, V: Visitor<'a>>(reading: &mut Reading<'a>, visitor: V) -> Result<V::Value, Error> {
    let start = reading.cursor.place();
    let read = visitor.visit_enum(Variant { reading, content: None });
    match read {
        Ok(read) if reading.cursor.place() != start => Ok(read),
        Ok(_) => Err(reading.give_up()),
        Err(error) => Err(reading.spoil(error)),
    }
}

/// Shows the variant whose name and content are the only member of the object that starts here. `depth` is the depth of
/// the object.
#[inline]
pub(super) fn show_member<'a, V: Visitor<'a>>(reading: &mut Reading<'a>, depth: Depth, visitor: V) -> Result<V::Value, Error> {
    let Ok(depth) = depth.deeper() else { return Err(reading.give_up()) };
    let mut is_read = false;
    if reading.cursor.enter_object() == Next::Nothing {
        return Err(reading.give_up());
    }
    let content = Some(Content { depth, is_read: &mut is_read });
    let read = visitor.visit_enum(Variant { reading, content });
    match read {
        Ok(read) if is_read && reading.cursor.next_member() == Next::Nothing => Ok(read),
        Ok(_) => Err(reading.give_up()),
        Err(error) => Err(reading.spoil(error)),
    }
}

impl<'r, 'a> Variant<'r, 'a> {
    /// Returns the content, or an error for a variant that has none.
    #[inline]
    fn content(self) -> Result<Part<'r, 'a>, Error> {
        match self.content {
            Some(content) => {
                *content.is_read = true;
                Ok(Part::new(self.reading, content.depth))
            }
            None => Err(self.reading.give_up()),
        }
    }
}

impl<'de> EnumAccess<'de> for Variant<'_, 'de> {
    type Error = Error;
    type Variant = Self;

    #[inline]
    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), Error> {
        let Reading { cursor, decoded, .. } = &mut *self.reading;
        let plain = if self.content.is_some() { cursor.plain_key() } else { cursor.plain_string() };
        let variant: Result<V::Value, Error> = if let Some(name) = plain {
            seed.deserialize(BorrowedStrDeserializer::new(name))
        } else {
            let name = if self.content.is_some() {
                cursor.key(decoded)
            } else {
                cursor.string(decoded)
            };
            let Some(name) = name else { return Err(self.reading.give_up()) };
            seed.deserialize(StrDeserializer::new(name))
        };
        match variant {
            Ok(variant) => Ok((variant, self)),
            Err(error) => Err(self.reading.spoil(error)),
        }
    }
}

impl<'de> VariantAccess<'de> for Variant<'_, 'de> {
    type Error = Error;

    #[inline]
    fn unit_variant(self) -> Result<(), Error> {
        // The type expects no content, so the only value that can be here is null.
        if self.content.is_some() {
            PhantomData.deserialize(self.content()?)
        } else {
            Ok(())
        }
    }

    #[inline]
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(self.content()?)
    }

    #[inline]
    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        self.content()?.deserialize_tuple(len, visitor)
    }

    #[inline]
    fn struct_variant<V: Visitor<'de>>(self, _fields: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        self.content()?.deserialize_map(visitor)
    }
}
