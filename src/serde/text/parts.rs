//! Writes the items of an array or the fields of an object, one after the other.

use crate::{
    error::Error,
    serde::{
        depth::Depth,
        text::{
            TextSerializer,
            room::{Comma, Room},
            unfinished::Unfinished,
        },
    },
};
use serde_core::{Serialize, ser};

/// An array or an object whose text has been started.
///
/// Whatever fails or panics along the way, the text is whole up to the last part. A part is either finished or removed
/// again.
pub(super) struct Parts<'r, 'o> {
    /// Where the text goes.
    pub(super) room: &'r mut Room<'o>,
    /// The depth of each part.
    pub(super) depth: Depth,
    /// What to write after the last part.
    end: End,
    /// Whether the next part needs a comma before it.
    pub(super) comma: Comma,
}

/// What comes after the last part.
#[derive(Clone, Copy, Debug)]
enum End {
    /// The end of an array.
    Array,
    /// The end of an object.
    Object,
    /// The end of an array inside an object, which together are a variant of an enum.
    ArrayOfVariant,
    /// The end of an object inside an object, which together are a variant of an enum.
    ObjectOfVariant,
}

impl<'r, 'o> Parts<'r, 'o> {
    /// Starts an array.
    #[inline]
    pub(super) fn array(depth: Depth, room: &'r mut Room<'o>) -> Parts<'r, 'o> {
        room.ascii(*b"[");
        Parts::behind(End::Array, depth, room)
    }

    /// Starts an object.
    #[inline]
    pub(super) fn object(depth: Depth, room: &'r mut Room<'o>) -> Parts<'r, 'o> {
        room.ascii(*b"{");
        Parts::behind(End::Object, depth, room)
    }

    /// Starts an object with the name of a variant as its only key, and an array as the value.
    #[inline]
    pub(super) fn array_of_variant(name: &'static str, depth: Depth, room: &'r mut Room<'o>) -> Parts<'r, 'o> {
        room.ascii(*b"{");
        room.name(Comma::Absent, name);
        room.ascii(*b"[");
        Parts::behind(End::ArrayOfVariant, depth, room)
    }

    /// Starts an object with the name of a variant as its only key, and another object as the value.
    #[inline]
    pub(super) fn object_of_variant(name: &'static str, depth: Depth, room: &'r mut Room<'o>) -> Parts<'r, 'o> {
        room.ascii(*b"{");
        room.name(Comma::Absent, name);
        room.ascii(*b"{");
        Parts::behind(End::ObjectOfVariant, depth, room)
    }

    /// Creates a container whose opening bracket is already at the end of `room`.
    #[inline]
    fn behind(end: End, depth: Depth, room: &'r mut Room<'o>) -> Parts<'r, 'o> {
        Parts {
            room,
            depth,
            end,
            comma: Comma::Absent,
        }
    }

    /// Finishes the part that started at `start`. It writes what comes before `value` with `in_front`, and then `value`
    /// itself. If `value` fails or either of them panics, the text ends at `start` again.
    ///
    /// Writing a key can panic too, when the text would get longer than a vector can be.
    #[expect(clippy::inline_always, reason = "the compiler has to see the name of a field, which is in `in_front`")]
    #[inline(always)]
    pub(super) fn complete<T: ?Sized + Serialize>(&mut self, start: u64, in_front: impl FnOnce(&mut Room<'o>), value: &T) -> Result<(), Error> {
        let mut part = Unfinished::at(self.room, start);
        in_front(part.room());
        let written = value.serialize(TextSerializer::at(part.room(), self.depth));
        part.finish();
        match written {
            Ok(()) => {
                self.comma = Comma::Present;
                self.room.hand_over_if_full()
            }
            Err(error) => {
                self.room.take_back(start, &error);
                Err(error)
            }
        }
    }

    /// Writes an item of an array.
    #[inline]
    pub(super) fn item<T: ?Sized + Serialize>(&mut self, item: &T) -> Result<(), Error> {
        let (start, comma) = (self.room.end(), self.comma);
        self.complete(start, |room| room.comma(comma), item)
    }

    /// Writes a member of an object whose key is a string.
    #[expect(clippy::inline_always, reason = "the compiler has to see the name")]
    #[inline(always)]
    pub(super) fn member<T: ?Sized + Serialize>(&mut self, name: &'static str, value: &T) -> Result<(), Error> {
        let (start, comma) = (self.room.end(), self.comma);
        self.complete(start, |room| room.name(comma, name), value)
    }

    /// Ends the container.
    #[inline]
    pub(super) fn finish(self) {
        match self.end {
            End::Array => self.room.ascii(*b"]"),
            End::Object => self.room.ascii(*b"}"),
            End::ArrayOfVariant => self.room.ascii(*b"]}"),
            End::ObjectOfVariant => self.room.ascii(*b"}}"),
        }
    }
}

/// Implements serde's traits for the items of an array.
macro_rules! serialize_items {
    ($($name:ident $method:ident;)*) => {$(
        impl ser::$name for Parts<'_, '_> {
            type Ok = ();
            type Error = Error;

            #[inline]
            fn $method<T: ?Sized + Serialize>(&mut self, item: &T) -> Result<(), Error> {
                self.item(item)
            }

            #[inline]
            fn end(self) -> Result<(), Error> {
                self.finish();
                Ok(())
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

impl ser::SerializeStructVariant for Parts<'_, '_> {
    type Ok = ();
    type Error = Error;

    #[expect(clippy::inline_always, reason = "the compiler has to see the name")]
    #[inline(always)]
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Error> {
        self.member(key, value)
    }

    #[inline]
    fn end(self) -> Result<(), Error> {
        self.finish();
        Ok(())
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use crate::serde::{
        depth::Depth,
        text::{
            parts::Parts,
            room::{Comma, Room},
        },
    };
    use alloc::vec::Vec;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn what_panics_in_front_of_a_value_leaves_nothing_of_itself() {
        let mut room = Room::behind(Vec::new());
        let mut parts = Parts::object(Depth::of_a_type(), &mut room);
        parts.member("x", &0).unwrap();
        let start = parts.room.end();
        let in_front = |room: &mut Room<'_>| {
            room.key(Comma::Present, "y");
            panic!("this key cannot be written");
        };
        assert!(catch_unwind(AssertUnwindSafe(|| parts.complete(start, in_front, &1))).is_err());
        parts.member("z", &2).unwrap();
        parts.finish();
        assert_eq!(room.into_string().unwrap(), r#"{"x":0,"z":2}"#);
    }
}
