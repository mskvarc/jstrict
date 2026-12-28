//! The fields of a struct.

use crate::{
    error::Error,
    serde::{
        serializer::SerializeObject,
        text::{parts::Parts, room::Room, write_value},
    },
};
use alloc::boxed::Box;
use serde_core::{Serialize, ser::SerializeStruct};

/// A struct while it's being written.
pub(super) enum Fields<'r, 'o> {
    /// An object with the fields of the struct.
    Object(Parts<'r, 'o>),
    /// A struct from another crate whose only field is JSON as text. The serializer for values builds it, because that
    /// one knows what such a struct has to look like.
    JsonText {
        /// The struct so far.
        built: Box<SerializeObject>,
        /// Where the text goes.
        room: &'r mut Room<'o>,
    },
}

impl SerializeStruct for Fields<'_, '_> {
    type Ok = ();
    type Error = Error;

    #[expect(clippy::inline_always, reason = "the compiler has to see the name")]
    #[inline(always)]
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Error> {
        match self {
            Fields::Object(object) => object.member(key, value),
            Fields::JsonText { built, .. } => built.serialize_field(key, value),
        }
    }

    #[inline]
    fn end(self) -> Result<(), Error> {
        match self {
            Fields::Object(object) => {
                object.finish();
                Ok(())
            }
            Fields::JsonText { built, room } => write_value(room, &SerializeStruct::end(*built)?),
        }
    }
}
