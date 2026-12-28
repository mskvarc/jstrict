//! The words of an [`Error`], which are those of the error that it holds.

use crate::error::{Error, Held};
#[cfg(feature = "serde")]
use crate::{error::RedactedMessage, message::write_location};
use core::fmt;

impl Error {
    /// Writes the message of [`redacted`](Error::redacted).
    pub(crate) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.held {
            Held::Parse(error) => error.write_redacted(f),
            Held::Shape(error) => error.write_redacted(f),
            Held::Canonical(error) => error.write_redacted(f),
            // Neither of them shows anything of the text or the float.
            Held::InvalidNumber(_) | Held::NonFinite(_) => fmt::Display::fmt(self, f),
            #[cfg(feature = "serde")]
            Held::Serde { message, location } => {
                f.write_str(match &message.redacted {
                    RedactedMessage::Same => &message.text,
                    RedactedMessage::Other(redacted) => redacted,
                    RedactedMessage::Unknown => "a value that a type of the program does not accept",
                })?;
                write_location(f, *location, None)
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.held {
            Held::Parse(error) => fmt::Display::fmt(error, f),
            Held::Shape(error) => fmt::Display::fmt(error, f),
            Held::Canonical(error) => fmt::Display::fmt(error, f),
            Held::InvalidNumber(error) => fmt::Display::fmt(error, f),
            Held::NonFinite(error) => fmt::Display::fmt(error, f),
            #[cfg(feature = "serde")]
            Held::Serde { message, location } => {
                f.write_str(&message.text)?;
                write_location(f, *location, None)
            }
        }
    }
}
