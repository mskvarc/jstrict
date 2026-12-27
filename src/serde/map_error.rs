//! The mistakes a type can make when it writes a map.

use crate::kind::Kind;
use core::fmt;

/// Why a map can't be written as a JSON object.
#[derive(Debug)]
pub(super) enum MapError {
    /// A value was written without a key before it.
    NoKey,
    /// A key was written where the value of the previous key should be.
    NoValue,
    /// The map ended right after a key.
    LastKeyHasNoValue,
    /// A key is of a kind that can't be turned into a string.
    KeyIs(Kind),
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapError::NoKey => f.write_str("a value of a map has no key"),
            MapError::NoValue => f.write_str("a key of a map has no value"),
            MapError::LastKeyHasNoValue => f.write_str("the last key of a map has no value"),
            MapError::KeyIs(kind) => {
                let kind = kind.with_article();
                write!(f, "a key of a map has to be a string, a number or a boolean, and this one is {kind}")
            }
        }
    }
}
