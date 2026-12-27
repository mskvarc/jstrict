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

use crate::{canonical::error::CanonicalError, value_ref::ValueRef};
use alloc::string::String;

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
    text::text_of(value.into())
}
