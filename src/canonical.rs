//! The canonical form of RFC 8785, for signatures and hashes.
//!
//! If `==` calls two documents equal, they have the same canonical text, or neither has one because of a duplicate key
//! or a number past the range of a double. So a signature over the text still holds if someone reorders the members,
//! changes the whitespace or spells a number differently. The form has no whitespace. It sorts members by the UTF-16
//! code units of their keys (section 3.2.3), and writes strings and numbers as ECMAScript does (section 3.2.2).
//!
//! It writes every number as a double, because the RFC does. **A number with more digits than a double can hold is
//! rounded** to the nearest one, and a number too small for a double becomes `0`. So two documents with different
//! numbers can have the same canonical text. [`Number::to_f64`] is `None` for a number that would change, and with
//! [`ValueRef::walk`] you can find them all.
//!
//! ```
//! use jstrict::{Document, canonical};
//!
//! let order = Document::parse(r#"{ "total": 1.50, "id": 7 }"#)?;
//! let mut numbers = order.walk().filter_map(|value| value.as_number());
//! assert!(numbers.all(|number| number.to_f64().is_some()));
//!
//! let signed = canonical::to_string(&order)?;
//! assert_eq!(signed, r#"{"id":7,"total":1.5}"#);
//! # Ok::<(), jstrict::Error>(())
//! ```
//!
//! [`Number::to_f64`]: crate::Number::to_f64

pub(crate) mod error;
mod text;

#[cfg(feature = "std")]
use crate::write::output::LARGEST;
use crate::{canonical::error::CanonicalError, value_ref::ValueRef};
use alloc::string::String;
#[cfg(feature = "std")]
use std::io;

/// Returns the canonical text of a document or a value.
///
/// The value itself doesn't change. A number with more digits than a double can hold is rounded, and one too small for
/// a double becomes `0`, as the [module docs](crate::canonical) explain.
///
/// ```
/// use jstrict::{canonical, json};
///
/// assert_eq!(canonical::to_string(&json!({"b": 1, "a": [true]}))?, r#"{"a":[true],"b":1}"#);
/// # Ok::<(), jstrict::CanonicalError>(())
/// ```
///
/// # Errors
///
/// [`DuplicateKey`](crate::CanonicalErrorKind::DuplicateKey) or
/// [`NumberOutOfRange`](crate::CanonicalErrorKind::NumberOutOfRange), because the RFC has no text for either. If a
/// value has several faults, the error is about one of them, and which one isn't promised.
#[doc(alias = "to_vec")]
pub fn to_string<'a>(value: impl Into<ValueRef<'a>>) -> Result<String, CanonicalError> {
    text::text_of(value.into(), |_| Ok(()))
}

/// Writes the canonical text of a document or a value to a file, a socket or a hasher.
///
/// It's the same text as that of [`to_string`], with the same rounding. It goes out in pieces of about 64 KiB, so a
/// long text doesn't take much memory, and `out` doesn't need a buffer. The hashers of the `digest` crates implement
/// `io::Write`, so they can be `out`. Pass `&mut out` if you need it afterwards.
///
/// It doesn't flush `out`. If `out` has a buffer, such as a `BufWriter`, flush it yourself. If you let it drop instead,
/// you won't see an error from its last bytes.
///
/// ```
/// use jstrict::{canonical, json};
///
/// let mut text = Vec::new();
/// canonical::write_to(&json!({"b": 1, "a": [true]}), &mut text)?;
/// assert_eq!(text, br#"{"a":[true],"b":1}"#);
/// # Ok::<(), std::io::Error>(())
/// ```
///
/// # Errors
///
/// - The first error of `out`, unchanged.
/// - An error of the kind [`InvalidData`](std::io::ErrorKind::InvalidData) that holds a [`CanonicalError`], if the
///   value has no canonical text. A part of the text can be in `out` by then, so don't use a hash of it.
#[cfg(feature = "std")]
pub fn write_to<'a>(value: impl Into<ValueRef<'a>>, mut out: impl io::Write) -> io::Result<()> {
    let rest = text::text_of(value.into(), |text| {
        if text.len() >= LARGEST {
            out.write_all(text.as_bytes())?;
            text.clear();
        }
        Ok::<(), Unwritten>(())
    });
    match rest {
        Ok(rest) => out.write_all(rest.as_bytes()),
        Err(Unwritten::Output(error)) => Err(error),
        Err(Unwritten::Value(error)) => Err(io::Error::new(io::ErrorKind::InvalidData, error)),
    }
}

/// Why [`write_to`] stops.
#[cfg(feature = "std")]
enum Unwritten {
    /// The value has no canonical text.
    Value(CanonicalError),
    /// The output has failed.
    Output(io::Error),
}

#[cfg(feature = "std")]
impl From<CanonicalError> for Unwritten {
    fn from(error: CanonicalError) -> Unwritten {
        Unwritten::Value(error)
    }
}

#[cfg(feature = "std")]
impl From<io::Error> for Unwritten {
    fn from(error: io::Error) -> Unwritten {
        Unwritten::Output(error)
    }
}
