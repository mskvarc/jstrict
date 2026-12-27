//! Sends a text to a file or a socket while it's being written.

use crate::{
    error::Error,
    serde::{
        depth::Depth,
        text::{
            TextSerializer,
            room::{Output, Room},
        },
    },
    write::output::LARGEST,
};
use serde_core::{Serialize, ser::Error as _};
use std::io;

/// Writes `value` to `out` in pieces.
///
/// The first error of `out` is returned unchanged. An error of a type is wrapped in an `io::Error` of the kind
/// `InvalidData`. If a piece of the failed part had already been sent, you get that error even if a surrounding type
/// has ignored it. The same goes for a panic of `out` that a type has caught.
pub(in crate::serde) fn stream<T: ?Sized + Serialize>(out: impl io::Write, value: &T) -> io::Result<()> {
    let mut stream = Stream {
        out,
        failure: None,
        spoiled: None,
    };
    let mut room = Room::in_front_of(&mut stream, LARGEST);
    let written = value.serialize(TextSerializer::at(&mut room, Depth::of_a_type()));
    let written = written.and_then(|()| room.hand_over());
    match (stream.failure, stream.spoiled, written) {
        (Some(failure), _, _) => Err(failure),
        (None, Some(error), _) | (None, None, Err(error)) => Err(io::Error::new(io::ErrorKind::InvalidData, error)),
        (None, None, Ok(())) => Ok(()),
    }
}

/// An `io::Write` that a [`Room`] sends its text to.
struct Stream<W> {
    /// The output.
    out: W,
    /// The first error of the output.
    failure: Option<io::Error>,
    /// The first error that left the text broken, so that it can't become JSON any more.
    spoiled: Option<Error>,
}

impl<W: io::Write> Output for Stream<W> {
    fn take(&mut self, piece: &[u8]) -> Result<(), Error> {
        if let Some(error) = &self.spoiled {
            return Err(error.clone());
        }
        if self.failure.is_none() {
            // A type can catch a panic of the output, and then nobody knows how much of the piece has been sent.
            self.spoiled = Some(Error::custom("the output panicked"));
            self.failure = self.out.write_all(piece).err();
            self.spoiled = None;
        }
        self.failure.as_ref().map_or(Ok(()), |failure| Err(Error::custom(failure)))
    }

    fn spoil(&mut self, error: &Error) {
        self.spoiled.get_or_insert_with(|| error.clone());
    }
}
