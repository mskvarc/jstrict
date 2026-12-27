//! Writes the members of a map, where a type writes a key and a value in turn.

use crate::{
    error::Error,
    serde::{
        map_error::MapError,
        text::{key::KeySerializer, parts::Parts, unfinished::Unfinished},
    },
};
use serde_core::{
    Serialize,
    ser::{Error as _, SerializeMap},
};

/// A map while it's being written.
pub(super) struct Members<'r, 'o> {
    /// The object so far.
    object: Parts<'r, 'o>,
    /// Where the current member starts, if its key has been written and its value hasn't.
    begun: Option<u64>,
}

impl<'r, 'o> Members<'r, 'o> {
    /// Creates the writer for the members of `object`, which doesn't have any yet.
    #[inline]
    pub(super) fn of(object: Parts<'r, 'o>) -> Members<'r, 'o> {
        Members { object, begun: None }
    }
}

impl SerializeMap for Members<'_, '_> {
    type Ok = ();
    type Error = Error;

    #[inline]
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Error> {
        if self.begun.is_some() {
            return Err(Error::custom(MapError::NoValue));
        }
        let Parts { room, depth, comma, .. } = &mut self.object;
        let start = room.end();
        let (depth, comma) = (*depth, *comma);
        let mut part = Unfinished::at(room, start);
        let written = key.serialize(KeySerializer::at(part.room(), depth, comma));
        part.finish();
        match written {
            Ok(()) => {
                self.begun = Some(start);
                Ok(())
            }
            Err(error) => {
                room.take_back(start, &error);
                Err(error)
            }
        }
    }

    #[inline]
    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
        let start = self.begun.take().ok_or_else(|| Error::custom(MapError::NoKey))?;
        self.object.complete(start, |_| {}, value)
    }

    #[inline]
    fn end(self) -> Result<(), Error> {
        if self.begun.is_some() {
            return Err(Error::custom(MapError::LastKeyHasNoValue));
        }
        self.object.finish();
        Ok(())
    }
}
