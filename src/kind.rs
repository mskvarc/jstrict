//! The six kinds of a JSON value.

use core::fmt;

/// One of the six kinds of JSON values in RFC 8259 section 1.
///
/// `Display` writes the word that the RFC uses, such as `boolean` for [`Kind::Bool`].
///
/// ```
/// use jstrict::{Kind, json};
///
/// assert_eq!(json!("text").kind(), Kind::String);
/// assert_eq!(Kind::Bool.to_string(), "boolean");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The literal `null`.
    Null,
    /// The literals `true` and `false`.
    Bool,
    /// A number.
    Number,
    /// A string.
    String,
    /// An array.
    Array,
    /// An object.
    Object,
}

impl Kind {
    /// The kind with its article, as messages need it.
    pub(crate) const fn with_article(self) -> &'static str {
        match self {
            Kind::Null => "null",
            Kind::Bool => "a boolean",
            Kind::Number => "a number",
            Kind::String => "a string",
            Kind::Array => "an array",
            Kind::Object => "an object",
        }
    }
}

/// One of the two kinds that contain other values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Container {
    /// An array.
    Array,
    /// An object.
    Object,
}

impl Container {
    /// Its kind.
    pub(crate) const fn kind(self) -> Kind {
        match self {
            Container::Array => Kind::Array,
            Container::Object => Kind::Object,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Kind::Null => "null",
            Kind::Bool => "boolean",
            Kind::Number => "number",
            Kind::String => "string",
            Kind::Array => "array",
            Kind::Object => "object",
        })
    }
}
