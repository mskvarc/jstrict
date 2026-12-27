//! Builds an array item by item.

use crate::{
    error::Error,
    serde::{
        capacity::capacity,
        depth::Depth,
        serializer::{Becomes, Serializer},
    },
    value::{Array, Value},
};
use serde_core::{Serialize, ser};

/// An array that a [`Serializer`] is building, for a sequence or a tuple.
///
/// You only need the name of this type if you write a wrapper around the serializer and have to store one.
///
/// ```
/// use jstrict::{Serializer, json};
/// use serde::{Serializer as _, ser::SerializeSeq};
///
/// let mut list = Serializer::new().serialize_seq(Some(2))?;
/// list.serialize_element("a")?;
/// list.serialize_element(&1)?;
/// assert_eq!(list.end()?, json!(["a", 1]));
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Debug)]
pub struct SerializeArray {
    /// The items so far.
    items: Array,
    /// The depth of the items.
    depth: Depth,
    /// What the array turns into when it's done.
    becomes: Becomes,
}

impl SerializeArray {
    /// Creates an empty array that expects `len` items at `depth`.
    pub(super) fn new(becomes: Becomes, depth: Depth, len: Option<usize>) -> SerializeArray {
        SerializeArray {
            items: Array::with_capacity(capacity(len)),
            depth,
            becomes,
        }
    }

    /// Appends an item.
    fn push<T: ?Sized + Serialize>(&mut self, item: &T) -> Result<(), Error> {
        self.items.push(item.serialize(Serializer::at(self.depth))?);
        Ok(())
    }

    /// Returns what the array turns into.
    fn finish(self) -> Result<Value, Error> {
        self.becomes.finish(self.items.into())
    }
}

/// Implements serde's traits for the items of an array.
macro_rules! serialize_items {
    ($($name:ident $method:ident;)*) => {$(
        impl ser::$name for SerializeArray {
            type Ok = Value;
            type Error = Error;

            fn $method<T: ?Sized + Serialize>(&mut self, item: &T) -> Result<(), Error> {
                self.push(item)
            }

            fn end(self) -> Result<Value, Error> {
                self.finish()
            }
        }
    )*};
}

serialize_items! {
    SerializeSeq serialize_element;
    SerializeTuple serialize_element;
    SerializeTupleStruct serialize_field;
    SerializeTupleVariant serialize_field;
}
