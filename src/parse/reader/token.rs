//! What a [`Reader`](crate::Reader) returns for each step.

use crate::number::Number;
use alloc::borrow::Cow;

/// One token of a JSON text, as a [`Reader`](crate::Reader) returns it.
///
/// The commas and colons of the text don't come up, because where they are says nothing that the other tokens don't. Two
/// tokens are equal if they mean the same, so the numbers `1` and `1.0` are, as everywhere in the crate.
///
/// ```
/// use jstrict::{ParseError, Reader, Token};
///
/// let tokens = Reader::new(r#"{"a": [1.50]}"#).collect::<Result<Vec<_>, ParseError>>()?;
/// assert!(matches!(
///     tokens.as_slice(),
///     [
///         Token::StartObject,
///         Token::Key(key),
///         Token::StartArray,
///         Token::Number(number),
///         Token::EndArray,
///         Token::EndObject,
///     ] if key == "a" && number.as_str() == "1.50"
/// ));
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Token<'a> {
    /// The literal `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, with its text as written.
    Number(&'a Number),
    /// A string that is a value, without quotes and escapes. It borrows from the text if it has no escape.
    String(Cow<'a, str>),
    /// The key of the next member of an object, without quotes and escapes. The value of the member comes next.
    Key(Cow<'a, str>),
    /// The bracket that opens an array.
    StartArray,
    /// The bracket that closes an array.
    EndArray,
    /// The brace that opens an object.
    StartObject,
    /// The brace that closes an object.
    EndObject,
}
