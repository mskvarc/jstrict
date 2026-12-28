//! The words of a [`ShapeError`].

use crate::{
    message::{LoneNumber, ShownKey, ShownText, write_location},
    shape_error::{Detail, ShapeError},
};
use core::fmt;

impl ShapeError {
    /// Writes the message of [`redacted`](ShapeError::redacted).
    ///
    /// A missing key is a word of the caller and not of the JSON, so it stays, and so do the steps of a JSON Pointer.
    pub(crate) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.details.detail {
            Detail::DuplicateKey { .. } => f.write_str("duplicate key")?,
            Detail::UnrepresentableNumber { target, .. } => write!(f, "expected a number that fits {target}, found another number")?,
            Detail::Custom { .. } => f.write_str("a value that the program does not accept")?,
            Detail::MissingKey { .. } | Detail::WrongKind { .. } | Detail::MissingItem { .. } | Detail::InvalidPointer { .. } => {
                return fmt::Display::fmt(self, f);
            }
        }
        write_location(f, self.location(), self.first_key_location())
    }
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.details.detail {
            Detail::MissingKey { key } if self.details.location.is_some() && !f.alternate() => {
                write!(f, "missing key {} in the object", ShownKey(key))?;
            }
            Detail::MissingKey { key } => write!(f, "missing key {}", ShownKey(key))?,
            Detail::DuplicateKey { key, .. } => write!(f, "duplicate key {}", ShownKey(key))?,
            Detail::WrongKind { expected, found } => {
                let (expected, found) = (expected.with_article(), found.with_article());
                write!(f, "expected {expected}, found {found}")?;
            }
            Detail::UnrepresentableNumber { number, target } => {
                write!(f, "expected a number that fits {target}, found {}", LoneNumber(number.as_str()))?;
            }
            Detail::Custom { message } => f.write_str(message)?,
            Detail::MissingItem { step } if self.details.location.is_some() && !f.alternate() => {
                write!(f, "missing item {} in the array", ShownKey(step))?;
            }
            Detail::MissingItem { step } => write!(f, "missing item {}", ShownKey(step))?,
            Detail::InvalidPointer { pointer } => {
                let needs = if pointer.starts_with('/') {
                    "a 0 or a 1 behind each ~"
                } else {
                    "a slash in front"
                };
                write!(f, "a JSON Pointer needs {needs}, and this one is {}", ShownText(pointer))?;
            }
        }
        write_location(f, self.location(), self.first_key_location())
    }
}
